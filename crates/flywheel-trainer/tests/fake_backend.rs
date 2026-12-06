//! The backend seam, driven through the fake: a snapshot lists system-connected trainers, and attaching yields a ready logical trainer or says why it cannot.

use flywheel_trainer::fake::FakeBackend;
use flywheel_trainer::{
    ConnectionState, DiscoveredTrainer, Feature, Features, Trainer, TrainerBackend, TrainerError,
    TrainerId,
};

fn ride_features() -> Features {
    Features {
        cadence: true,
        power_measurement: true,
        power_target_setting: true,
        ..Features::default()
    }
}

fn backend_with_two_trainers() -> FakeBackend {
    let backend = FakeBackend::new();
    backend.add_trainer("fake-trainer-1", "Test Trainer A", ride_features());
    backend.add_trainer("fake-trainer-2", "Test Trainer B", ride_features());
    backend
}

#[tokio::test]
async fn a_snapshot_lists_system_connected_trainers() {
    let backend = backend_with_two_trainers();
    backend.set_system_connected("fake-trainer-2", false);

    let connected = backend
        .connected_trainers()
        .await
        .expect("the snapshot is available");
    assert_eq!(connected.len(), 1);
    assert_eq!(connected[0].id.as_str(), "fake-trainer-1");
    assert_eq!(connected[0].name, "Test Trainer A");
}

#[tokio::test]
async fn a_snapshot_does_not_change_when_read_twice() {
    let backend = backend_with_two_trainers();
    assert_eq!(backend.connected_trainers().await.unwrap().len(), 2);
    assert_eq!(backend.connected_trainers().await.unwrap().len(), 2);
}

#[tokio::test]
async fn connecting_without_a_scan_yields_a_trainer_ready_to_ride() {
    let backend = backend_with_two_trainers();

    let trainer = backend
        .connect(&TrainerId::new("fake-trainer-1"))
        .await
        .expect("the trainer connects");

    assert_eq!(trainer.features(), ride_features());
    assert_eq!(
        *trainer.connection_state().borrow(),
        ConnectionState::Connected
    );
    trainer
        .set_target_power(150)
        .await
        .expect("control was granted while connecting");
}

#[tokio::test]
async fn a_trainer_without_target_power_is_refused_without_ending_the_system_link() {
    let backend = FakeBackend::new();
    backend.add_trainer(
        "fake-trainer-3",
        "Test Trainer C",
        ride_features().without(Feature::PowerTargetSetting),
    );

    assert_eq!(
        backend
            .connect(&TrainerId::new("fake-trainer-3"))
            .await
            .err(),
        Some(TrainerError::FeatureNotSupported(
            Feature::PowerTargetSetting
        ))
    );
    let link = backend.last_connected().expect("the link was made");
    assert_eq!(
        *link.connection_state().borrow(),
        ConnectionState::Disconnected
    );
    assert_eq!(backend.connected_trainers().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_trainer_without_power_measurement_names_that_feature() {
    let backend = FakeBackend::new();
    backend.add_trainer(
        "fake-trainer-3",
        "Test Trainer C",
        ride_features().without(Feature::PowerMeasurement),
    );

    assert_eq!(
        backend
            .connect(&TrainerId::new("fake-trainer-3"))
            .await
            .err(),
        Some(TrainerError::FeatureNotSupported(Feature::PowerMeasurement))
    );
}

#[tokio::test]
async fn a_trainer_that_refuses_control_is_held_by_another_app() {
    let backend = backend_with_two_trainers();
    backend.refuse_control("fake-trainer-2");

    assert_eq!(
        backend
            .connect(&TrainerId::new("fake-trainer-2"))
            .await
            .err(),
        Some(TrainerError::ControlHeldByAnotherApp)
    );
    let link = backend.last_connected().expect("the link was made");
    assert_eq!(
        *link.connection_state().borrow(),
        ConnectionState::Disconnected
    );
    assert_eq!(backend.connected_trainers().await.unwrap().len(), 2);
}

#[tokio::test]
async fn taking_the_system_link_down_drops_the_active_logical_trainer() {
    let backend = backend_with_two_trainers();
    let trainer = backend
        .connect(&TrainerId::new("fake-trainer-1"))
        .await
        .unwrap();
    let mut state = trainer.connection_state();

    backend.set_system_connected("fake-trainer-1", false);

    state.changed().await.unwrap();
    assert_eq!(*state.borrow_and_update(), ConnectionState::Dropped);
    assert_eq!(backend.connected_trainers().await.unwrap().len(), 1);
}

#[tokio::test]
async fn bluetooth_off_fails_the_snapshot_and_the_attachment() {
    let backend = backend_with_two_trainers();
    backend.set_bluetooth_available(false);

    assert_eq!(
        backend.connected_trainers().await.err(),
        Some(TrainerError::BluetoothUnavailable)
    );
    assert_eq!(
        backend
            .connect(&TrainerId::new("fake-trainer-1"))
            .await
            .err(),
        Some(TrainerError::BluetoothUnavailable)
    );
}

#[tokio::test]
async fn a_trainer_that_was_never_added_cannot_be_connected() {
    let backend = backend_with_two_trainers();

    assert_eq!(
        backend
            .connect(&TrainerId::new("fake-trainer-9"))
            .await
            .err(),
        Some(TrainerError::ConnectionFailed)
    );
}

#[test]
fn ids_and_names_stay_out_of_debug_output() {
    let found = DiscoveredTrainer {
        id: TrainerId::new("fake-trainer-1"),
        name: "Test Trainer A".to_owned(),
    };

    let text = format!("{found:?} {:?}", found.id);

    assert!(!text.contains("fake-trainer-1"));
    assert!(!text.contains("Test Trainer A"));
}

#[test]
fn a_missing_feature_is_named_in_plain_words() {
    assert_eq!(
        Feature::PowerTargetSetting.to_string(),
        "target power control"
    );
    assert_eq!(Feature::PowerMeasurement.to_string(), "power measurement");
    assert_eq!(
        TrainerError::FeatureNotSupported(Feature::PowerTargetSetting).to_string(),
        "the trainer does not support target power control"
    );
}
