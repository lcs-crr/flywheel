//! A scriptable trainer that implements [`Trainer`] without any Bluetooth. Tests in Flywheel use it
//! to drive rides: they inject readings, drop the connection and refuse control, then inspect what
//! the ride asked of the trainer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use async_trait::async_trait;
use tokio::sync::{broadcast, watch};

use crate::backend::{DiscoveredTrainer, TrainerBackend, TrainerId, prepare};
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

/// A request the fake has accepted, in the order it arrived: a run command, a target power, or a road grade in whole percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Run(Command),
    Target(u16),
    Grade(i32),
}

#[derive(Debug, Default)]
struct State {
    features: Features,
    control_refused: bool,
    control_granted: bool,
    last_target_power: Option<u16>,
    target_history: Vec<u16>,
    simulation_params: Option<SimulationParams>,
    commands: Vec<Command>,
    sent: Vec<Sent>,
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
        self.connection.send_if_modified(|state| {
            if *state == ConnectionState::Connected {
                *state = ConnectionState::Dropped;
                true
            } else {
                false
            }
        });
    }

    pub fn last_target_power(&self) -> Option<u16> {
        self.state().last_target_power
    }

    /// Every target power the trainer accepted, in order.
    pub fn target_history(&self) -> Vec<u16> {
        self.state().target_history.clone()
    }

    pub fn simulation_params(&self) -> Option<SimulationParams> {
        self.state().simulation_params
    }

    /// Every target, grade and run command the trainer accepted, in order.
    pub fn sent(&self) -> Vec<Sent> {
        self.state().sent.clone()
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

    /// Records a run command once control allows it.
    fn run(&self, command: Command) -> Result<(), TrainerError> {
        let mut state = self.require_control(None)?;
        state.commands.push(command);
        state.sent.push(Sent::Run(command));
        Ok(())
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
        state.target_history.push(watts);
        state.sent.push(Sent::Target(watts));
        Ok(())
    }

    async fn set_simulation_params(&self, params: SimulationParams) -> Result<(), TrainerError> {
        let mut state = self.require_control(Some(Feature::SimulationParameters))?;
        state.simulation_params = Some(params);
        Ok(())
    }

    async fn set_simulation_grade(&self, percent: i32) -> Result<(), TrainerError> {
        let mut state = self.require_control(Some(Feature::SimulationParameters))?;
        state.simulation_params = Some(SimulationParams::at_grade(percent as f32));
        state.sent.push(Sent::Grade(percent));
        Ok(())
    }

    async fn start(&self) -> Result<(), TrainerError> {
        self.run(Command::Start)
    }

    async fn pause(&self) -> Result<(), TrainerError> {
        self.run(Command::Pause)
    }

    async fn stop(&self) -> Result<(), TrainerError> {
        self.run(Command::Stop)
    }

    async fn disconnect(&self) -> Result<(), TrainerError> {
        self.state().control_granted = false;
        self.connection.send_replace(ConnectionState::Disconnected);
        Ok(())
    }
}

/// What the fake backend knows about one trainer.
#[derive(Debug, Clone)]
struct FakeDevice {
    name: String,
    features: Features,
    refuses_control: bool,
    system_connected: bool,
}

#[derive(Default)]
struct BackendState {
    devices: HashMap<String, FakeDevice>,
    bluetooth_off: bool,
    connect_attempts: usize,
    /// How many of the next connections fail, before connections succeed again.
    failing_connects: usize,
    last_connected: Option<Arc<FakeTrainer>>,
    active_trainers: HashMap<String, Weak<FakeTrainer>>,
}

/// A backend whose system-connected trainers a test adds. Connecting builds a logical [`FakeTrainer`] with the features the test chose for it.
#[derive(Default)]
pub struct FakeBackend {
    state: Arc<Mutex<BackendState>>,
}

impl FakeBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a trainer that is system-connected and can be attached to.
    pub fn add_trainer(&self, id: &str, name: &str, features: Features) {
        self.lock().devices.insert(
            id.to_owned(),
            FakeDevice {
                name: name.to_owned(),
                features,
                refuses_control: false,
                system_connected: true,
            },
        );
    }

    /// Sets whether `id` has a system Bluetooth link. Taking the link down drops its active logical trainer.
    pub fn set_system_connected(&self, id: &str, connected: bool) {
        let mut state = self.lock();
        let device = state
            .devices
            .get_mut(id)
            .expect("a trainer is added before its system link is changed");
        device.system_connected = connected;
        let active = if connected {
            None
        } else {
            state.active_trainers.get(id).and_then(Weak::upgrade)
        };
        drop(state);
        if let Some(active) = active {
            active.drop_connection();
        }
    }

    /// Makes Bluetooth off or on. While it is off, scans and connections fail.
    pub fn set_bluetooth_available(&self, available: bool) {
        self.lock().bluetooth_off = !available;
    }

    /// Makes the trainer `id` refuse control, as a trainer that another app holds does.
    pub fn refuse_control(&self, id: &str) {
        self.lock()
            .devices
            .get_mut(id)
            .expect("a trainer is added before control is refused")
            .refuses_control = true;
    }

    /// Makes the next `count` connections fail, as a trainer that is out of range does. Connections after them succeed again.
    pub fn fail_next_connects(&self, count: usize) {
        self.lock().failing_connects = count;
    }

    /// How many connections have been attempted, whether or not they succeeded.
    pub fn connect_attempts(&self) -> usize {
        self.lock().connect_attempts
    }

    /// The trainer that the last connection made, ready or not. Tests use it to inject readings and to check the link.
    pub fn last_connected(&self) -> Option<Arc<FakeTrainer>> {
        self.lock().last_connected.clone()
    }

    fn lock(&self) -> MutexGuard<'_, BackendState> {
        self.state
            .lock()
            .expect("fake backend state lock was poisoned")
    }
}

#[async_trait]
impl TrainerBackend for FakeBackend {
    async fn connected_trainers(&self) -> Result<Vec<DiscoveredTrainer>, TrainerError> {
        let state = self.lock();
        if state.bluetooth_off {
            return Err(TrainerError::BluetoothUnavailable);
        }
        let mut trainers: Vec<_> = state
            .devices
            .iter()
            .filter(|(_, device)| device.system_connected)
            .map(|(id, device)| DiscoveredTrainer {
                id: TrainerId::new(id),
                name: device.name.clone(),
            })
            .collect();
        trainers.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
        Ok(trainers)
    }

    async fn connect(&self, id: &TrainerId) -> Result<Arc<dyn Trainer>, TrainerError> {
        let (features, refuses_control) = {
            let mut state = self.lock();
            state.connect_attempts += 1;
            if state.bluetooth_off {
                return Err(TrainerError::BluetoothUnavailable);
            }
            if state.failing_connects > 0 {
                state.failing_connects -= 1;
                return Err(TrainerError::ConnectionFailed);
            }
            let device = state
                .devices
                .get(id.as_str())
                .ok_or(TrainerError::ConnectionFailed)?;
            if !device.system_connected {
                return Err(TrainerError::ConnectionFailed);
            }
            (device.features, device.refuses_control)
        };
        let fake = Arc::new(FakeTrainer::new(features));
        if refuses_control {
            fake.refuse_control();
        }
        {
            let mut state = self.lock();
            state.last_connected = Some(Arc::clone(&fake));
            state
                .active_trainers
                .insert(id.as_str().to_owned(), Arc::downgrade(&fake));
        }
        prepare(fake).await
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

    #[tokio::test]
    async fn records_targets_grades_and_run_commands_in_the_order_sent() {
        let trainer = power_trainer();
        trainer.request_control().await.unwrap();

        trainer.set_target_power(150).await.unwrap();
        trainer.start().await.unwrap();
        trainer.set_simulation_grade(3).await.unwrap();
        trainer.set_target_power(200).await.unwrap();

        assert_eq!(
            trainer.sent(),
            vec![
                Sent::Target(150),
                Sent::Run(Command::Start),
                Sent::Grade(3),
                Sent::Target(200),
            ]
        );
        assert_eq!(
            trainer.simulation_params(),
            Some(SimulationParams::at_grade(3.0))
        );
    }

    #[tokio::test]
    async fn a_refused_grade_is_not_recorded() {
        let trainer = power_trainer();
        trainer.without_feature(Feature::SimulationParameters);
        trainer.request_control().await.unwrap();

        assert_eq!(
            trainer.set_simulation_grade(3).await,
            Err(TrainerError::FeatureNotSupported(
                Feature::SimulationParameters
            ))
        );
        assert_eq!(trainer.sent(), Vec::new());
    }

    #[tokio::test]
    async fn disconnecting_ends_the_logical_session_and_releases_control() {
        let trainer = power_trainer();
        trainer.request_control().await.unwrap();

        trainer.disconnect().await.unwrap();

        assert_eq!(
            *trainer.connection_state().borrow(),
            ConnectionState::Disconnected
        );
        assert_eq!(
            trainer.set_target_power(200).await,
            Err(TrainerError::NotConnected)
        );
    }
}
