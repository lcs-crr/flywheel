//! Finding trainers and connecting to one. A [`TrainerBackend`] scans for trainers that advertise FTMS and hands out a connected [`Trainer`]. The BlueZ backend does this over Bluetooth, and the fake backend does it for tests.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;

use crate::{Feature, Trainer, TrainerError};

/// The capabilities that Flywheel cannot ride without: target power (ERG mode) and power measurement.
pub(crate) const REQUIRED_FEATURES: [Feature; 2] =
    [Feature::PowerTargetSetting, Feature::PowerMeasurement];

/// An opaque ID that tells one trainer from another across scans and launches. For BlueZ it is the device address, so nothing outside the Bluetooth module may print or log it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TrainerId(String);

impl TrainerId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for TrainerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TrainerId(<redacted>)")
    }
}

/// A system-connected trainer that is ready to attach over FTMS. Its name is what the rider reads in the list, and it is redacted from debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct DiscoveredTrainer {
    pub id: TrainerId,
    pub name: String,
}

impl fmt::Debug for DiscoveredTrainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiscoveredTrainer")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// Lists trainers whose system Bluetooth link is already connected and attaches to one through FTMS. The app holds one backend, and tests hold the fake.
#[async_trait]
pub trait TrainerBackend: Send + Sync {
    /// Returns a snapshot of system-connected trainers whose FTMS services are resolved and exposed.
    async fn connected_trainers(&self) -> Result<Vec<DiscoveredTrainer>, TrainerError>;
    /// Attaches logically to an already connected trainer `id`, reads what it advertises, and asks for control. It never establishes or ends the system Bluetooth link.
    async fn connect(&self, id: &TrainerId) -> Result<Arc<dyn Trainer>, TrainerError>;
}

/// The checks that both backends make once the link is up. A trainer without the required features, or one that refuses control, is disconnected again so that it is not left half-connected.
pub(crate) async fn prepare(trainer: Arc<dyn Trainer>) -> Result<Arc<dyn Trainer>, TrainerError> {
    let features = trainer.features();
    if let Some(missing) = REQUIRED_FEATURES
        .into_iter()
        .find(|feature| !features.supports(*feature))
    {
        let _ = trainer.disconnect().await;
        return Err(TrainerError::FeatureNotSupported(missing));
    }
    match trainer.request_control().await {
        Ok(()) => Ok(trainer),
        Err(error) => {
            let _ = trainer.disconnect().await;
            Err(match error {
                TrainerError::ControlNotPermitted => TrainerError::ControlHeldByAnotherApp,
                _ => TrainerError::ConnectionFailed,
            })
        }
    }
}
