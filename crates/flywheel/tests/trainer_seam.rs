//! Drives the fake trainer through the `Trainer` trait object that the app holds, with no window.

use std::sync::Arc;

use flywheel_trainer::fake::{Command, FakeTrainer};
use flywheel_trainer::{ConnectionState, Features, Reading, Trainer, TrainerError};

#[tokio::test]
async fn a_ride_drives_the_trainer_through_the_trait_object() {
    let fake = Arc::new(FakeTrainer::new(Features {
        power_target_setting: true,
        ..Features::default()
    }));
    let trainer: Arc<dyn Trainer> = fake.clone();
    let mut connection = trainer.connection_state();
    let mut readings = trainer.readings();

    trainer.request_control().await.unwrap();
    trainer.set_target_power(210).await.unwrap();
    trainer.start().await.unwrap();

    fake.inject_reading(Reading {
        power_watts: Some(208),
        ..Reading::default()
    });
    assert_eq!(readings.recv().await.unwrap().power_watts, Some(208));

    fake.drop_connection();
    connection.changed().await.unwrap();
    assert_eq!(*connection.borrow(), ConnectionState::Dropped);
    assert_eq!(trainer.stop().await, Err(TrainerError::NotConnected));

    assert_eq!(fake.last_target_power(), Some(210));
    assert_eq!(fake.commands(), vec![Command::Start]);
}
