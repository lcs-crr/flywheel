//! The pure logic of Flywheel: the workout model, the ride logic and the FTP analysis. It has no GTK and no Bluetooth dependency, so it is tested without widgets.

mod ftp;
mod settings;
mod store;

pub use ftp::{Ftp, FtpError};
pub use settings::{RememberedTrainer, Settings, SettingsError};
pub use store::{LoadOutcome, SettingsStore};
