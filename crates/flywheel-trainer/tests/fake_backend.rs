//! The discovery seam, driven through the fake backend: a scan reports trainers as they appear,
//! connecting yields a ready trainer or says why it cannot, and names and IDs stay out of debug output.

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
async fn a_scan_reports_each_trainer_as_it_is_shown() {
    let backend = backend_with_two_trainers();
    let mut scan = backend.scan().await.expect("the scan starts");

    backend.show("fake-trainer-1");
    backend.show("fake-trainer-2");

    let first = scan.next().await.expect("the first trainer is found");
    assert_eq!(first.id.as_str(), "fake-trainer-1");
    assert_eq!(first.name, "Test Trainer A");
    let second = scan.next().await.expect("the second trainer is found");
    assert_eq!(second.id.as_str(), "fake-trainer-2");
    assert_eq!(second.name, "Test Trainer B");
}

#[tokio::test]
async fn each_sighting_is_reported_so_the_caller_decides_about_duplicates() {
    let backend = backend_with_two_trainers();
    let mut scan = backend.scan().await.expect("the scan starts");

    backend.show("fake-trainer-1");
    backend.show("fake-trainer-1");

    assert_eq!(
        scan.next().await.expect("a sighting").id.as_str(),
        "fake-trainer-1"
    );
    assert_eq!(
        scan.next().await.expect("a sighting").id.as_str(),
        "fake-trainer-1"
    );
}

#[tokio::test]
async fn dropping_a_scan_stops_it() {
    let backend = backend_with_two_trainers();
    let scan = backend.scan().await.expect("the scan starts");
    assert_eq!(backend.active_scans(), 1);

    drop(scan);

    assert_eq!(backend.active_scans(), 0);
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
async fn a_trainer_without_target_power_is_refused_and_disconnected() {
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
}

#[tokio::test]
async fn bluetooth_off_fails_both_the_scan_and_the_connection() {
    let backend = backend_with_two_trainers();
    backend.set_bluetooth_available(false);

    assert_eq!(
        backend.scan().await.err(),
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
