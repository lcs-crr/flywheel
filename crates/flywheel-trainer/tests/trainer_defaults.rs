//! The small rules of the trainer API: how a trainer's features are asked and named, what the default grade request sends, and the parts of the FTMS decoder that only a short packet reaches.

use std::sync::Mutex;

use async_trait::async_trait;
use flywheel_trainer::fake::FakeTrainer;
use flywheel_trainer::ftms::{ResultCode, decode_indoor_bike_data};
use flywheel_trainer::{
    ConnectionState, Feature, Features, Reading, SimulationParams, Trainer, TrainerError,
};
use tokio::sync::{broadcast, watch};

const EVERY_FEATURE: [Feature; 8] = [
    Feature::AverageSpeed,
    Feature::Cadence,
    Feature::TotalDistance,
    Feature::ResistanceLevel,
    Feature::HeartRate,
    Feature::PowerMeasurement,
    Feature::PowerTargetSetting,
    Feature::SimulationParameters,
];

fn all_features() -> Features {
    Features {
        average_speed: true,
        cadence: true,
        total_distance: true,
        resistance_level: true,
        heart_rate: true,
        power_measurement: true,
        power_target_setting: true,
        simulation_parameters: true,
    }
}

#[test]
fn taking_a_feature_away_removes_that_feature_and_no_other() {
    for removed in EVERY_FEATURE {
        let features = all_features().without(removed);
        for feature in EVERY_FEATURE {
            assert_eq!(
                features.supports(feature),
                feature != removed,
                "{removed:?}"
            );
        }
    }
}

#[test]
fn each_feature_is_named_in_the_words_a_rider_reads() {
    let names: Vec<String> = EVERY_FEATURE.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        [
            "average speed",
            "cadence",
            "total distance",
            "resistance level",
            "heart rate",
            "power measurement",
            "target power control",
            "simulation parameters",
        ]
    );
}

#[test]
fn a_fake_trainer_advertises_the_features_it_was_last_given() {
    let trainer = FakeTrainer::new(Features::default());
    assert!(!trainer.features().supports(Feature::PowerMeasurement));

    trainer.set_features(all_features());

    assert!(trainer.features().supports(Feature::PowerMeasurement));
}

/// A trainer that keeps the simulation parameters it is given and leaves `set_simulation_grade` to the trait's default.
struct Recorder {
    connection: watch::Sender<ConnectionState>,
    readings: broadcast::Sender<Reading>,
    params: Mutex<Vec<SimulationParams>>,
}

#[async_trait]
impl Trainer for Recorder {
    fn features(&self) -> Features {
        Features::default()
    }

    fn connection_state(&self) -> watch::Receiver<ConnectionState> {
        self.connection.subscribe()
    }

    fn readings(&self) -> broadcast::Receiver<Reading> {
        self.readings.subscribe()
    }

    async fn request_control(&self) -> Result<(), TrainerError> {
        Ok(())
    }

    async fn set_target_power(&self, _watts: u16) -> Result<(), TrainerError> {
        Ok(())
    }

    async fn set_simulation_params(&self, params: SimulationParams) -> Result<(), TrainerError> {
        self.params.lock().unwrap().push(params);
        Ok(())
    }

    async fn start(&self) -> Result<(), TrainerError> {
        Ok(())
    }

    async fn pause(&self) -> Result<(), TrainerError> {
        Ok(())
    }

    async fn stop(&self) -> Result<(), TrainerError> {
        Ok(())
    }

    async fn disconnect(&self) -> Result<(), TrainerError> {
        Ok(())
    }
}

#[tokio::test]
async fn a_grade_request_to_a_trainer_with_no_grade_of_its_own_sends_the_grade_as_simulation_parameters()
 {
    let trainer = Recorder {
        connection: watch::channel(ConnectionState::Connected).0,
        readings: broadcast::channel(4).0,
        params: Mutex::new(Vec::new()),
    };

    trainer.set_simulation_grade(5).await.unwrap();

    assert_eq!(
        *trainer.params.lock().unwrap(),
        vec![SimulationParams::at_grade(5.0)]
    );
}

#[test]
fn a_success_code_is_not_an_error() {
    assert_eq!(ResultCode::Success.into_result(), Ok(()));
}

#[test]
fn an_indoor_bike_packet_that_ends_inside_a_field_it_skips_is_malformed() {
    // The flags say average speed follows, and no speed is sent, but the packet ends after the flags.
    assert!(matches!(
        decode_indoor_bike_data(&[0b11, 0]),
        Err(TrainerError::Malformed { len: 2, .. })
    ));
}
