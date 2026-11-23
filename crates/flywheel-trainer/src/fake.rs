//! A scriptable trainer that implements [`Trainer`] without any Bluetooth. Tests in Flywheel use it
//! to drive rides: they inject readings, drop the connection and refuse control, then inspect what
//! the ride asked of the trainer.

use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use tokio::sync::{broadcast, watch};

use crate::{ConnectionState, Feature, Features, Reading, SimulationParams, Trainer, TrainerError};

/// Readings a slow subscriber can fall behind by before it starts missing them.
const READING_BUFFER: usize = 64;

/// A run command the fake has accepted, in the order it arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Start,
    Pause,
    Stop,
}

#[derive(Debug, Default)]
struct State {
    features: Features,
    control_refused: bool,
    control_granted: bool,
    last_target_power: Option<u16>,
    simulation_params: Option<SimulationParams>,
    commands: Vec<Command>,
}

/// A scripted trainer. It checks requests the way a real trainer does: a connection is needed,
/// control must be granted, and a feature must be advertised. It records what it accepted so a
/// test can inspect it.
pub struct FakeTrainer {
    state: Mutex<State>,
    connection: watch::Sender<ConnectionState>,
    readings: broadcast::Sender<Reading>,
}

impl FakeTrainer {
    /// A connected trainer that advertises `features` and has not granted control.
    pub fn new(features: Features) -> Self {
        let (connection, _) = watch::channel(ConnectionState::Connected);
        let (readings, _) = broadcast::channel(READING_BUFFER);
        Self {
            state: Mutex::new(State {
                features,
                ..State::default()
            }),
            connection,
            readings,
        }
    }

    pub fn set_features(&self, features: Features) {
        self.state().features = features;
    }

    pub fn without_feature(&self, feature: Feature) {
        let mut state = self.state();
        state.features = state.features.without(feature);
    }

    /// Makes every later request for control fail with `ControlNotPermitted`.
    pub fn refuse_control(&self) {
        self.state().control_refused = true;
    }

    /// Sends a reading to every subscriber.
    pub fn inject_reading(&self, reading: Reading) {
        // With no subscribers the send fails, which is fine: nobody is listening.
        let _ = self.readings.send(reading);
    }

    /// Takes the link down. Control goes with it.
    pub fn drop_connection(&self) {
        self.state().control_granted = false;
        self.connection.send_replace(ConnectionState::Dropped);
    }

    pub fn last_target_power(&self) -> Option<u16> {
        self.state().last_target_power
    }

    pub fn simulation_params(&self) -> Option<SimulationParams> {
        self.state().simulation_params
    }

    pub fn commands(&self) -> Vec<Command> {
        self.state().commands.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("fake trainer state lock was poisoned")
    }

    fn require_connection(&self) -> Result<(), TrainerError> {
        if *self.connection.borrow() == ConnectionState::Connected {
            Ok(())
        } else {
            Err(TrainerError::NotConnected)
        }
    }

    /// Checks a request that needs control, and the feature it uses if there is one.
    fn require_control(
        &self,
        feature: Option<Feature>,
    ) -> Result<MutexGuard<'_, State>, TrainerError> {
        self.require_connection()?;
        let state = self.state();
        if let Some(feature) = feature
            && !state.features.supports(feature)
        {
            return Err(TrainerError::FeatureNotSupported(feature));
        }
        if !state.control_granted {
            return Err(TrainerError::ControlNotPermitted);
        }
        Ok(state)
    }
}

#[async_trait]
impl Trainer for FakeTrainer {
    fn features(&self) -> Features {
        self.state().features
    }

    fn connection_state(&self) -> watch::Receiver<ConnectionState> {
        self.connection.subscribe()
    }

    fn readings(&self) -> broadcast::Receiver<Reading> {
        self.readings.subscribe()
    }

    async fn request_control(&self) -> Result<(), TrainerError> {
        self.require_connection()?;
        let mut state = self.state();
        if state.control_refused {
            return Err(TrainerError::ControlNotPermitted);
        }
        state.control_granted = true;
        Ok(())
    }

    async fn set_target_power(&self, watts: u16) -> Result<(), TrainerError> {
        let mut state = self.require_control(Some(Feature::PowerTargetSetting))?;
        state.last_target_power = Some(watts);
        Ok(())
    }

    async fn set_simulation_params(&self, params: SimulationParams) -> Result<(), TrainerError> {
        let mut state = self.require_control(Some(Feature::SimulationParameters))?;
        state.simulation_params = Some(params);
        Ok(())
    }

    async fn start(&self) -> Result<(), TrainerError> {
        self.require_control(None)?.commands.push(Command::Start);
        Ok(())
    }

    async fn pause(&self) -> Result<(), TrainerError> {
        self.require_control(None)?.commands.push(Command::Pause);
        Ok(())
    }

    async fn stop(&self) -> Result<(), TrainerError> {
        self.require_control(None)?.commands.push(Command::Stop);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Feature, Features, Reading, SimulationParams, TrainerError};

    fn power_trainer() -> FakeTrainer {
        FakeTrainer::new(Features {
            power_target_setting: true,
            simulation_parameters: true,
            ..Features::default()
        })
    }

    #[tokio::test]
    async fn refuses_target_power_until_control_is_requested() {
        let trainer = power_trainer();

        assert_eq!(
            trainer.set_target_power(200).await,
            Err(TrainerError::ControlNotPermitted)
        );

        trainer.request_control().await.unwrap();
        trainer.set_target_power(200).await.unwrap();

        assert_eq!(trainer.last_target_power(), Some(200));
    }

    #[tokio::test]
    async fn refused_control_stays_refused() {
        let trainer = power_trainer();
        trainer.refuse_control();

        assert_eq!(
            trainer.request_control().await,
            Err(TrainerError::ControlNotPermitted)
        );
        assert_eq!(
            trainer.set_target_power(200).await,
            Err(TrainerError::ControlNotPermitted)
        );
    }

    #[tokio::test]
    async fn reports_a_feature_the_trainer_lacks_as_unsupported() {
        let trainer = power_trainer();
        trainer.without_feature(Feature::PowerTargetSetting);
        trainer.request_control().await.unwrap();

        assert_eq!(
            trainer.set_target_power(200).await,
            Err(TrainerError::FeatureNotSupported(
                Feature::PowerTargetSetting
            ))
        );
    }

    #[tokio::test]
    async fn dropping_the_connection_publishes_it_and_fails_later_calls() {
        let trainer = power_trainer();
        let mut state = trainer.connection_state();
        assert_eq!(*state.borrow(), ConnectionState::Connected);

        trainer.drop_connection();

        state.changed().await.unwrap();
        assert_eq!(*state.borrow_and_update(), ConnectionState::Dropped);
        assert_eq!(
            trainer.request_control().await,
            Err(TrainerError::NotConnected)
        );
    }

    #[tokio::test]
    async fn delivers_injected_readings_to_subscribers() {
        let trainer = power_trainer();
        let mut readings = trainer.readings();
        let reading = Reading {
            speed_kmh: Some(25.0),
            cadence_rpm: Some(90.0),
            power_watts: Some(250),
            heart_rate_bpm: None,
        };

        trainer.inject_reading(reading);

        assert_eq!(readings.recv().await, Ok(reading));
    }

    #[tokio::test]
    async fn records_run_commands_and_simulation_parameters_after_control() {
        let trainer = power_trainer();
        assert_eq!(
            trainer.start().await,
            Err(TrainerError::ControlNotPermitted)
        );
        trainer.request_control().await.unwrap();
        let params = SimulationParams {
            wind_speed_mps: 0.0,
            grade_percent: 3.0,
            crr: 0.004,
            cw_kg_per_m: 0.51,
        };

        trainer.set_simulation_params(params).await.unwrap();
        trainer.start().await.unwrap();
        trainer.pause().await.unwrap();
        trainer.stop().await.unwrap();

        assert_eq!(trainer.simulation_params(), Some(params));
        assert_eq!(
            trainer.commands(),
            vec![Command::Start, Command::Pause, Command::Stop]
        );
    }
}
