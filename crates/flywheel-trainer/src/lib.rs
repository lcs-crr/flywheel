//! Control of a Bluetooth bike trainer. Flywheel finds trainers through a [`TrainerBackend`] and talks to a connected trainer through the [`Trainer`] trait. The BlueZ backend does both over FTMS, and the fake backend does both for tests. The replay backend, built on the fake, plays a recorded ride so the interface can be previewed without a trainer.

pub mod backend;
pub mod bluez;
pub mod fake;
pub mod ftms;
pub mod replay;

use std::fmt;

use async_trait::async_trait;
use tokio::sync::{broadcast, watch};

pub use backend::{DiscoveredTrainer, TrainerBackend, TrainerId};

/// What a trainer advertises in its Fitness Machine Feature characteristic (0x2ACC).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features {
    pub average_speed: bool,
    pub cadence: bool,
    pub total_distance: bool,
    pub resistance_level: bool,
    pub heart_rate: bool,
    pub power_measurement: bool,
    pub power_target_setting: bool,
    pub simulation_parameters: bool,
}

/// One capability named in [`Features`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    AverageSpeed,
    Cadence,
    TotalDistance,
    ResistanceLevel,
    HeartRate,
    PowerMeasurement,
    PowerTargetSetting,
    SimulationParameters,
}

impl Features {
    /// Whether the trainer advertises `feature`.
    pub fn supports(&self, feature: Feature) -> bool {
        match feature {
            Feature::AverageSpeed => self.average_speed,
            Feature::Cadence => self.cadence,
            Feature::TotalDistance => self.total_distance,
            Feature::ResistanceLevel => self.resistance_level,
            Feature::HeartRate => self.heart_rate,
            Feature::PowerMeasurement => self.power_measurement,
            Feature::PowerTargetSetting => self.power_target_setting,
            Feature::SimulationParameters => self.simulation_parameters,
        }
    }

    /// These features with `feature` taken away.
    pub fn without(mut self, feature: Feature) -> Self {
        match feature {
            Feature::AverageSpeed => self.average_speed = false,
            Feature::Cadence => self.cadence = false,
            Feature::TotalDistance => self.total_distance = false,
            Feature::ResistanceLevel => self.resistance_level = false,
            Feature::HeartRate => self.heart_rate = false,
            Feature::PowerMeasurement => self.power_measurement = false,
            Feature::PowerTargetSetting => self.power_target_setting = false,
            Feature::SimulationParameters => self.simulation_parameters = false,
        }
        self
    }
}

/// The capability in words a rider reads, as in "does not support target power control".
impl fmt::Display for Feature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Feature::AverageSpeed => "average speed",
            Feature::Cadence => "cadence",
            Feature::TotalDistance => "total distance",
            Feature::ResistanceLevel => "resistance level",
            Feature::HeartRate => "heart rate",
            Feature::PowerMeasurement => "power measurement",
            Feature::PowerTargetSetting => "target power control",
            Feature::SimulationParameters => "simulation parameters",
        })
    }
}

/// Where the link to the trainer stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    /// The link was up and went down without the rider asking for it.
    Dropped,
}

/// Everything Flywheel asks of a trainer. The Bluetooth client implements it over FTMS, and the
/// fake implements it for tests.
#[async_trait]
pub trait Trainer: Send + Sync {
    /// The capabilities the trainer advertised when it connected. Empty before then.
    fn features(&self) -> Features;
    /// Connection state, published as it changes.
    fn connection_state(&self) -> watch::Receiver<ConnectionState>;
    /// Readings as they arrive. A subscriber receives the readings sent after it subscribed.
    fn readings(&self) -> broadcast::Receiver<Reading>;
    /// Asks for control of the trainer. Other requests fail until control is granted.
    async fn request_control(&self) -> Result<(), TrainerError>;
    /// Holds `watts` (ERG mode).
    async fn set_target_power(&self, watts: u16) -> Result<(), TrainerError>;
    /// Sets the indoor bike simulation parameters.
    async fn set_simulation_params(&self, params: SimulationParams) -> Result<(), TrainerError>;
    /// Sets the road grade to `percent`, with no wind and a typical road bike's resistance. A trainer that
    /// does not advertise simulation parameters refuses it.
    async fn set_simulation_grade(&self, percent: i32) -> Result<(), TrainerError> {
        self.set_simulation_params(SimulationParams::at_grade(percent as f32))
            .await
    }
    async fn start(&self) -> Result<(), TrainerError>;
    async fn pause(&self) -> Result<(), TrainerError>;
    async fn stop(&self) -> Result<(), TrainerError>;
    /// Ends Flywheel's logical trainer session, stops its subscriptions and leaves the system Bluetooth link alone.
    async fn disconnect(&self) -> Result<(), TrainerError>;
}

/// One sample from the Indoor Bike Data characteristic (0x2AD2). A field is `None` when the trainer
/// did not send it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub speed_kmh: Option<f32>,
    pub cadence_rpm: Option<f32>,
    /// Signed, because the specification allows negative instantaneous power.
    pub power_watts: Option<i16>,
    pub heart_rate_bpm: Option<u8>,
}

/// Indoor bike simulation: the wind, road grade and rolling and air resistance a trainer models.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimulationParams {
    pub wind_speed_mps: f32,
    pub grade_percent: f32,
    pub crr: f32,
    pub cw_kg_per_m: f32,
}

impl SimulationParams {
    /// The parameters for a road at `grade_percent`, with no wind and a typical road bike's resistance (Crr 0.004, Cw 0.51 kg/m).
    pub fn at_grade(grade_percent: f32) -> Self {
        Self {
            wind_speed_mps: 0.0,
            grade_percent,
            crr: 0.004,
            cw_kg_per_m: 0.51,
        }
    }
}

/// Why a trainer operation or a trainer message could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TrainerError {
    /// A value from the trainer does not fit the byte layout in the FTMS specification.
    #[error("{characteristic} is malformed: {len} bytes do not fit its layout")]
    Malformed {
        characteristic: &'static str,
        len: usize,
    },
    /// The trainer does not advertise the capability that the request needs.
    #[error("the trainer does not support {0}")]
    FeatureNotSupported(Feature),
    /// Bluetooth is switched off, or the computer has no Bluetooth adapter to scan or connect with.
    #[error("Bluetooth is off, or no Bluetooth adapter was found")]
    BluetoothUnavailable,
    /// Another app holds control of the trainer, so this app cannot take it.
    #[error("another app is already controlling the trainer")]
    ControlHeldByAnotherApp,
    /// The link to the trainer could not be made, or the trainer did not answer.
    #[error("the connection to the trainer failed")]
    ConnectionFailed,
    /// The request needs a connected trainer, and none is connected.
    #[error("no trainer is connected")]
    NotConnected,
    /// The trainer answered a control request with "op code not supported".
    #[error("the trainer does not support this control request")]
    OpCodeNotSupported,
    /// The trainer rejected the parameters of a control request.
    #[error("the trainer rejected the parameters of a control request")]
    InvalidParameter,
    /// The trainer failed to carry out a control request.
    #[error("the trainer failed to carry out a control request")]
    OperationFailed,
    /// The trainer refused a control request because control is not granted.
    #[error("the trainer does not permit this control request")]
    ControlNotPermitted,
}
