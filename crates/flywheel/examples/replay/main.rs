//! Runs the real app with a replay trainer in place of a Bluetooth one, so the interface can be previewed without sitting on the bike. The trainer plays a recorded ride whatever the ride asks of it. See the README for what the recording looks like and what the preview keeps on disk.
//!
//! ```sh
//! cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flywheel::{APP_ID, RideClock, RunOptions, run_with};
use flywheel_core::{Ftp, LoadOutcome, Settings, SettingsError, SettingsStore};
use flywheel_trainer::replay::{Recording, ReplayBackend};
use gtk::glib;

/// The recording that plays when none is given: ten synthetic minutes around a 200 W FTP.
const SAMPLE: &str = include_str!("sample.csv");
/// The FTP that a new preview starts with, so that the first-launch prompt does not interrupt every preview. The sample recording is made around it.
const SEEDED_FTP_WATTS: i64 = 200;
/// The fastest the preview may run, which keeps a mistyped factor from flooding the app with readings.
const FASTEST: f64 = 1000.0;

const USAGE: &str = "\
Runs Flywheel on a recorded ride instead of a Bluetooth trainer.

Usage: cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]

  --replay FILE    The recording to play: a CSV with the header
                   seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm
                   Without it, a synthetic ten-minute ride plays.
  --speed FACTOR   How many times faster than real time the ride and the
                   recording run, from just above 0 up to 1000. The default is 1.
  -h, --help       Shows this text.";

struct Options {
    recording: Option<PathBuf>,
    speed: f64,
}

/// Reads the command line, without the program name. `Ok(None)` means that help was asked for.
fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        recording: None,
        speed: 1.0,
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "-h" | "--help" => return Ok(None),
            "--replay" => {
                let path = args.next().ok_or("--replay needs a file")?;
                options.recording = Some(PathBuf::from(path));
            }
            "--speed" => {
                let value = args.next().ok_or("--speed needs a number")?;
                options.speed = match value.parse::<f64>() {
                    Ok(speed) if speed.is_finite() && speed > 0.0 && speed <= FASTEST => speed,
                    _ => return Err(format!("--speed must be above 0 and at most {FASTEST}")),
                };
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Some(options))
}

/// A ride clock that runs `speed` times as fast as the system's, so that a ride and a recording that play at the same factor stay together.
struct ScaledClock {
    origin: Instant,
    speed: f64,
}

impl RideClock for ScaledClock {
    fn now(&self) -> Duration {
        self.origin.elapsed().mul_f64(self.speed)
    }
}

/// Writes a settings file with the seeded FTP if there is none, and leaves any file that is there alone, valid or not.
fn seed_settings(path: &Path) {
    let store = SettingsStore::new(path);
    if !matches!(
        store.load(),
        LoadOutcome::NoValidSettings(SettingsError::Missing)
    ) {
        return;
    }
    let ftp = Ftp::new(SEEDED_FTP_WATTS).expect("the seeded FTP is a valid FTP");
    match store.save(&Settings::new(ftp)) {
        Ok(()) => println!("replay: started a new preview with an FTP of {SEEDED_FTP_WATTS} W"),
        Err(error) => eprintln!("replay: could not write {}: {error}", path.display()),
    }
}

fn main() -> ExitCode {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("replay: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let text = match &options.recording {
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("replay: cannot read {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        },
        None => SAMPLE.to_owned(),
    };
    let recording = match Recording::parse(&text) {
        Ok(recording) => recording,
        Err(error) => {
            let name = options
                .recording
                .as_ref()
                .map_or("the sample".to_owned(), |path| path.display().to_string());
            eprintln!("replay: {name}: {error}");
            return ExitCode::FAILURE;
        }
    };

    // The preview keeps its own settings and workouts, so it never reads or writes the rider's own.
    let config = glib::user_config_dir().join("flywheel-replay");
    let data = glib::user_data_dir().join("flywheel-replay");
    let settings_path = config.join("settings.json");
    seed_settings(&settings_path);
    println!(
        "replay: playing {} at {}x, with settings in {} and workouts in {}",
        options
            .recording
            .as_ref()
            .map_or("the sample".to_owned(), |path| path.display().to_string()),
        options.speed,
        config.display(),
        data.display(),
    );

    run_with(RunOptions {
        // A different ID from the app's, so that a launch beside an installed Flywheel starts this window and does not just activate that one.
        app_id: format!("{APP_ID}.Replay"),
        settings_path,
        workouts_dir: data.join("workouts"),
        trainer_backend: Arc::new(ReplayBackend::new(recording, options.speed)),
        ride_clock: Arc::new(ScaledClock {
            origin: Instant::now(),
            speed: options.speed,
        }),
    });
    ExitCode::SUCCESS
}
