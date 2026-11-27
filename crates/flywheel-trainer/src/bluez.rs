//! The BlueZ backend. It finds FTMS trainers and talks to them through `bluer`, the client for the BlueZ Bluetooth daemon. This repository has no trainer to run it against: the code compiles and its pure parts are tested, and real-hardware behaviour is left to a human check.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bluer::gatt::remote::Characteristic;
use bluer::{
    Adapter, AdapterEvent, Address, Device, DeviceEvent, DeviceProperty, DiscoveryFilter,
    DiscoveryTransport, ErrorKind, Session, Uuid,
};
use futures::{Stream, StreamExt};
use tokio::sync::{Mutex as AsyncMutex, OnceCell, broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::backend::{DiscoveredTrainer, Scan, TrainerBackend, TrainerId, prepare};
use crate::ftms::{self, ControlRequest, ControlResponse};
use crate::{ConnectionState, Feature, Features, Reading, SimulationParams, Trainer, TrainerError};

/// The Bluetooth base UUID with its 32-bit prefix left out: every assigned 16-bit number is `short` followed by this.
const BLUETOOTH_BASE: u128 = 0x0000_1000_8000_0080_5f9b_34fb;

/// The full 128-bit UUID of a 16-bit number that the Bluetooth SIG assigned.
const fn assigned(short: u16) -> Uuid {
    Uuid::from_u128(((short as u128) << 96) | BLUETOOTH_BASE)
}

const FTMS_SERVICE: Uuid = assigned(0x1826);
const FITNESS_MACHINE_FEATURE: Uuid = assigned(0x2ACC);
const INDOOR_BIKE_DATA: Uuid = assigned(0x2AD2);
const CONTROL_POINT: Uuid = assigned(0x2AD9);

/// How long the trainer may take to answer a control request before the request is given up.
const CONTROL_DEADLINE: Duration = Duration::from_secs(5);
/// How long BlueZ may take to resolve the trainer's services once the link is up.
const SERVICES_DEADLINE: Duration = Duration::from_secs(10);
/// How many readings or answers a slow subscriber can miss before it starts missing them.
const BUFFER: usize = 64;

/// The bluer error kinds that carry no data, each with the label that diagnostics name it by. A label is a lowercase phrase of letters and spaces, with no digits, so it can never hold an address, a device name or a serial number. Every kind that is not listed is named "other", including each kind that carries data.
const LABELS: &[(ErrorKind, &str)] = &[
    (ErrorKind::AlreadyConnected, "already connected"),
    (ErrorKind::AlreadyExists, "already exists"),
    (ErrorKind::AuthenticationCanceled, "authentication canceled"),
    (ErrorKind::AuthenticationFailed, "authentication failed"),
    (ErrorKind::AuthenticationRejected, "authentication rejected"),
    (ErrorKind::AuthenticationTimeout, "authentication timed out"),
    (
        ErrorKind::ConnectionAttemptFailed,
        "connection attempt failed",
    ),
    (ErrorKind::DoesNotExist, "device does not exist"),
    (ErrorKind::Failed, "general failure"),
    (ErrorKind::InProgress, "operation in progress"),
    (ErrorKind::InvalidArguments, "invalid arguments"),
    (ErrorKind::InvalidLength, "invalid length"),
    (ErrorKind::NotAvailable, "not available"),
    (ErrorKind::NotAuthorized, "not authorized"),
    (ErrorKind::NotReady, "not ready"),
    (ErrorKind::NotSupported, "not supported"),
    (ErrorKind::NotPermitted, "not permitted"),
    (ErrorKind::InvalidOffset, "invalid offset"),
    (ErrorKind::ServicesUnresolved, "services not resolved"),
    (ErrorKind::NotRegistered, "not registered"),
    (
        ErrorKind::NotificationSessionStopped,
        "notification session stopped",
    ),
    (ErrorKind::IndicationUnconfirmed, "indication not confirmed"),
    (ErrorKind::NotFound, "not found"),
    (
        ErrorKind::AdvertisementMonitorRejected,
        "advertisement monitor rejected",
    ),
    (ErrorKind::DiscoveryActive, "discovery active"),
];

/// The fixed label that names a bluer error in diagnostics. It reads the error's kind only through [`LABELS`], and never its message, so neither BlueZ's text nor the data that a kind carries can reach a log line.
fn error_label(error: &bluer::Error) -> &'static str {
    LABELS
        .iter()
        .find(|(kind, _)| *kind == error.kind)
        .map_or("other", |&(_, label)| label)
}

/// Logs that `operation` failed for the reason `label` names. Both are fixed words, so the line cannot carry anything from BlueZ or from the device.
fn warn_failed(operation: &'static str, label: &'static str) {
    log::warn!("{operation} failed: {label}");
}

/// Turns a BlueZ failure while scanning or taking the adapter into the error that the rider sees, which is that Bluetooth cannot be used now. The failure is logged first, with the operation that failed.
fn unavailable(operation: &'static str) -> impl FnOnce(bluer::Error) -> TrainerError {
    move |error| {
        warn_failed(operation, error_label(&error));
        TrainerError::BluetoothUnavailable
    }
}

/// Turns a BlueZ failure while connecting or reading the trainer into the error that the rider sees. The failure is logged first, with the operation that failed, and the error keeps no detail.
fn failed(operation: &'static str) -> impl FnOnce(bluer::Error) -> TrainerError {
    move |error| {
        warn_failed(operation, error_label(&error));
        TrainerError::ConnectionFailed
    }
}

/// Keeps the value of a BlueZ call whose failure the caller can go on without. A failure is logged with the operation that failed, and the result is `None`.
fn reported<T>(operation: &'static str, result: bluer::Result<T>) -> Option<T> {
    result
        .map_err(|error| warn_failed(operation, error_label(&error)))
        .ok()
}

/// Notes a failed disconnect at Info, not Warn. BlueZ refuses to disconnect a device that is already gone, which leaves the same state, so a refusal after a drop is expected and says nothing is wrong. The label is fixed, as for every bluer error.
fn note_disconnect(result: bluer::Result<()>) {
    if let Err(error) = result {
        log::info!(
            "disconnecting from the device failed: {}",
            error_label(&error)
        );
    }
}

/// Scans and connects through the system's Bluetooth daemon. The session opens on first use, so building the backend touches nothing on D-Bus.
#[derive(Default)]
pub struct BluezBackend {
    session: OnceCell<Session>,
}

impl BluezBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// The default adapter, which must be powered on.
    async fn powered_adapter(&self) -> Result<Adapter, TrainerError> {
        let session = self
            .session
            .get_or_try_init(Session::new)
            .await
            .map_err(unavailable("opening the Bluetooth session"))?;
        let adapter = session
            .default_adapter()
            .await
            .map_err(unavailable("finding the default adapter"))?;
        if !adapter
            .is_powered()
            .await
            .map_err(unavailable("checking whether the adapter is powered"))?
        {
            return Err(TrainerError::BluetoothUnavailable);
        }
        Ok(adapter)
    }
}

#[async_trait]
impl TrainerBackend for BluezBackend {
    async fn scan(&self) -> Result<Scan, TrainerError> {
        let adapter = self.powered_adapter().await?;
        adapter
            .set_discovery_filter(DiscoveryFilter {
                uuids: [FTMS_SERVICE].into_iter().collect(),
                transport: DiscoveryTransport::Le,
                ..DiscoveryFilter::default()
            })
            .await
            .map_err(unavailable("setting the discovery filter"))?;
        let events = adapter
            .discover_devices()
            .await
            .map_err(unavailable("starting discovery"))?;
        let (sender, found) = mpsc::unbounded_channel();
        let task = tokio::spawn(report_trainers(adapter, events, sender));
        Ok(Scan::new(found, move || task.abort()))
    }

    async fn connect(&self, id: &TrainerId) -> Result<Arc<dyn Trainer>, TrainerError> {
        let adapter = self.powered_adapter().await?;
        let address: Address = id.as_str().parse().map_err(|_| {
            // The parse error carries the address text, so only a fixed label is logged.
            warn_failed("connecting to the device", "invalid address");
            TrainerError::ConnectionFailed
        })?;
        let device = adapter
            .device(address)
            .map_err(failed("getting the device handle"))?;
        if !device
            .is_connected()
            .await
            .map_err(failed("checking whether the device is connected"))?
        {
            device
                .connect()
                .await
                .map_err(failed("connecting to the device"))?;
        }
        let trainer = match BluezTrainer::open(device.clone()).await {
            Ok(trainer) => trainer,
            Err(error) => {
                note_disconnect(device.disconnect().await);
                return Err(error);
            }
        };
        prepare(Arc::new(trainer)).await
    }
}

/// Sends each FTMS device that the scan sees. Dropping the discovery stream ends the discovery, so aborting this task stops the scan.
async fn report_trainers(
    adapter: Adapter,
    events: impl Stream<Item = AdapterEvent>,
    sender: mpsc::UnboundedSender<DiscoveredTrainer>,
) {
    futures::pin_mut!(events);
    while let Some(event) = events.next().await {
        let AdapterEvent::DeviceAdded(address) = event else {
            continue;
        };
        let Some(device) = reported("getting the device handle", adapter.device(address)) else {
            continue;
        };
        let advertises_ftms = reported("reading the advertised services", device.uuids().await)
            .flatten()
            .is_some_and(|uuids| uuids.contains(&FTMS_SERVICE));
        if !advertises_ftms {
            continue;
        }
        let name = reported("reading the device's name", device.name().await)
            .flatten()
            .unwrap_or_else(|| "Unnamed trainer".to_owned());
        let found = DiscoveredTrainer {
            id: TrainerId::new(address.to_string()),
            name,
        };
        if sender.send(found).is_err() {
            return;
        }
    }
}

/// A trainer connected over BlueZ. Tasks that the trainer owns pump its readings, its control answers and its link state, and they stop when it is dropped.
pub struct BluezTrainer {
    device: Device,
    features: Features,
    control_point: Characteristic,
    connection: watch::Sender<ConnectionState>,
    readings: broadcast::Sender<Reading>,
    answers: broadcast::Sender<ControlResponse>,
    /// Holds one control request at a time, so that each answer is matched to the request it answers.
    requests: AsyncMutex<()>,
    tasks: Vec<JoinHandle<()>>,
}

impl BluezTrainer {
    /// Reads what the trainer advertises and subscribes to its readings and answers. The control point is subscribed before any request is sent, so no answer is missed.
    async fn open(device: Device) -> Result<Self, TrainerError> {
        wait_for_services(&device).await?;
        let feature_characteristic = characteristic(&device, FITNESS_MACHINE_FEATURE).await?;
        let features = ftms::decode_features(
            &feature_characteristic
                .read()
                .await
                .map_err(failed("reading the fitness machine features"))?,
        )?;
        let control_point = characteristic(&device, CONTROL_POINT).await?;
        let indoor_bike = characteristic(&device, INDOOR_BIKE_DATA).await?;

        let (connection, _) = watch::channel(ConnectionState::Connected);
        let (readings, _) = broadcast::channel(BUFFER);
        let (answers, _) = broadcast::channel(BUFFER);
        let indoor_notifications = indoor_bike
            .notify()
            .await
            .map_err(failed("subscribing to indoor bike data"))?;
        let answer_notifications = control_point
            .notify()
            .await
            .map_err(failed("subscribing to control point answers"))?;
        let tasks = vec![
            tokio::spawn(pump_readings(indoor_notifications, readings.clone())),
            tokio::spawn(pump_answers(answer_notifications, answers.clone())),
            tokio::spawn(watch_link(device.clone(), connection.clone())),
        ];

        Ok(Self {
            device,
            features,
            control_point,
            connection,
            readings,
            answers,
            requests: AsyncMutex::new(()),
            tasks,
        })
    }

    fn require_connected(&self) -> Result<(), TrainerError> {
        if *self.connection.borrow() == ConnectionState::Connected {
            Ok(())
        } else {
            Err(TrainerError::NotConnected)
        }
    }

    fn require_feature(&self, feature: Feature) -> Result<(), TrainerError> {
        if self.features.supports(feature) {
            Ok(())
        } else {
            Err(TrainerError::FeatureNotSupported(feature))
        }
    }

    /// Writes one request to the control point and waits for the answer that carries its opcode.
    async fn send(&self, request: ControlRequest) -> Result<(), TrainerError> {
        self.require_connected()?;
        let _turn = self.requests.lock().await;
        let bytes = ftms::encode_control_request(request);
        let opcode = bytes.first().copied().unwrap_or_default();
        let mut answers = self.answers.subscribe();
        self.control_point
            .write(&bytes)
            .await
            .map_err(failed("writing a control request"))?;
        let answer = match timeout(CONTROL_DEADLINE, wait_for_answer(&mut answers, opcode)).await {
            Ok(answer) => answer?,
            Err(_) => return Err(TrainerError::OperationFailed),
        };
        answer.result.into_result()
    }
}

impl Drop for BluezTrainer {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

#[async_trait]
impl Trainer for BluezTrainer {
    fn features(&self) -> Features {
        self.features
    }

    fn connection_state(&self) -> watch::Receiver<ConnectionState> {
        self.connection.subscribe()
    }

    fn readings(&self) -> broadcast::Receiver<Reading> {
        self.readings.subscribe()
    }

    async fn request_control(&self) -> Result<(), TrainerError> {
        self.send(ControlRequest::RequestControl).await
    }

    async fn set_target_power(&self, watts: u16) -> Result<(), TrainerError> {
        self.require_feature(Feature::PowerTargetSetting)?;
        self.send(ControlRequest::SetTargetPower { watts }).await
    }

    async fn set_simulation_params(&self, params: SimulationParams) -> Result<(), TrainerError> {
        self.require_feature(Feature::SimulationParameters)?;
        self.send(ControlRequest::SetSimulationParams(params)).await
    }

    async fn start(&self) -> Result<(), TrainerError> {
        self.send(ControlRequest::Start).await
    }

    async fn pause(&self) -> Result<(), TrainerError> {
        self.send(ControlRequest::Pause).await
    }

    async fn stop(&self) -> Result<(), TrainerError> {
        self.send(ControlRequest::Stop).await
    }

    async fn disconnect(&self) -> Result<(), TrainerError> {
        self.connection.send_replace(ConnectionState::Disconnected);
        // BlueZ refuses to disconnect a device that is already gone, which leaves the same state.
        note_disconnect(self.device.disconnect().await);
        Ok(())
    }
}

/// Waits until BlueZ has read the trainer's services, which it does shortly after the link comes up.
async fn wait_for_services(device: &Device) -> Result<(), TrainerError> {
    let resolved = async {
        // A failed check counts as not resolved yet, so the wait goes on. Its failure is logged once for the whole wait, or a persistent error would flood the log on every pass.
        let mut failure_logged = false;
        while !device.is_services_resolved().await.unwrap_or_else(|error| {
            if !failure_logged {
                warn_failed(
                    "checking whether the services are resolved",
                    error_label(&error),
                );
                failure_logged = true;
            }
            false
        }) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    timeout(SERVICES_DEADLINE, resolved)
        .await
        .map_err(|_| TrainerError::ConnectionFailed)
}

/// The characteristic with `uuid` in the FTMS service.
async fn characteristic(device: &Device, uuid: Uuid) -> Result<Characteristic, TrainerError> {
    for service in device
        .services()
        .await
        .map_err(failed("listing the device's services"))?
    {
        if service
            .uuid()
            .await
            .map_err(failed("reading a service's UUID"))?
            != FTMS_SERVICE
        {
            continue;
        }
        for candidate in service
            .characteristics()
            .await
            .map_err(failed("listing a service's characteristics"))?
        {
            if candidate
                .uuid()
                .await
                .map_err(failed("reading a characteristic's UUID"))?
                == uuid
            {
                return Ok(candidate);
            }
        }
    }
    Err(TrainerError::ConnectionFailed)
}

async fn pump_readings(
    notifications: impl Stream<Item = Vec<u8>>,
    readings: broadcast::Sender<Reading>,
) {
    futures::pin_mut!(notifications);
    while let Some(bytes) = notifications.next().await {
        if let Ok(reading) = ftms::decode_indoor_bike_data(&bytes) {
            let _ = readings.send(reading);
        }
    }
}

async fn pump_answers(
    notifications: impl Stream<Item = Vec<u8>>,
    answers: broadcast::Sender<ControlResponse>,
) {
    futures::pin_mut!(notifications);
    while let Some(bytes) = notifications.next().await {
        log_answer(&bytes);
        if let Ok(answer) = ftms::decode_control_response(&bytes) {
            let _ = answers.send(answer);
        }
    }
}

/// Logs one Control Point answer by the request it answers and its result, both named by fixed words. It reads the raw bytes before the decoder does, so a reserved result code is logged as "unknown" rather than dropped without a trace.
fn log_answer(bytes: &[u8]) {
    if let &[0x80, request_opcode, result, ..] = bytes {
        log::info!(
            "control point answered: request {}, result {}",
            ftms::request_name(request_opcode),
            ftms::result_name(result)
        );
    }
}

/// Marks the link as dropped when BlueZ reports that the trainer went away without the rider asking. A disconnect the rider asked for has already been published, so it is left alone.
async fn watch_link(device: Device, connection: watch::Sender<ConnectionState>) {
    let Some(events) = reported("watching the device's link", device.events().await) else {
        return;
    };
    futures::pin_mut!(events);
    while let Some(event) = events.next().await {
        if let DeviceEvent::PropertyChanged(DeviceProperty::Connected(false)) = event {
            connection.send_if_modified(|state| {
                let was_connected = *state == ConnectionState::Connected;
                if was_connected {
                    *state = ConnectionState::Dropped;
                }
                was_connected
            });
        }
    }
}

async fn wait_for_answer(
    answers: &mut broadcast::Receiver<ControlResponse>,
    opcode: u8,
) -> Result<ControlResponse, TrainerError> {
    loop {
        match answers.recv().await {
            Ok(answer) if answer.request_opcode == opcode => return Ok(answer),
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return Err(TrainerError::ConnectionFailed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ftms_identifiers_are_the_assigned_bluetooth_numbers() {
        let uuid = |text: &str| Uuid::parse_str(text).expect("a valid UUID");

        assert_eq!(FTMS_SERVICE, uuid("00001826-0000-1000-8000-00805f9b34fb"));
        assert_eq!(
            FITNESS_MACHINE_FEATURE,
            uuid("00002acc-0000-1000-8000-00805f9b34fb")
        );
        assert_eq!(
            INDOOR_BIKE_DATA,
            uuid("00002ad2-0000-1000-8000-00805f9b34fb")
        );
        assert_eq!(CONTROL_POINT, uuid("00002ad9-0000-1000-8000-00805f9b34fb"));
    }

    /// An address from the IANA documentation range. No label may contain any part of it.
    const DOCUMENTATION_ADDRESS: &str = "00:00:5E:00:53:01";

    fn bluer_error(kind: bluer::ErrorKind, message: &str) -> bluer::Error {
        bluer::Error {
            kind,
            message: message.to_owned(),
        }
    }

    #[test]
    fn an_invalid_address_error_is_named_without_any_part_of_the_address() {
        let error = bluer_error(
            bluer::ErrorKind::InvalidAddress(DOCUMENTATION_ADDRESS.to_owned()),
            &format!("Invalid address {DOCUMENTATION_ADDRESS}"),
        );

        let label = error_label(&error).to_ascii_lowercase();

        assert!(!label.contains(&DOCUMENTATION_ADDRESS.to_ascii_lowercase()));
        for octet in DOCUMENTATION_ADDRESS.split(':') {
            assert!(
                !label.contains(octet.to_ascii_lowercase().as_str()),
                "the label {label:?} shares the octet {octet}"
            );
        }
    }

    #[test]
    fn a_kind_that_carries_data_gets_the_catch_all_label() {
        let address = DOCUMENTATION_ADDRESS.to_owned();
        let kinds = [
            bluer::ErrorKind::InvalidAddress(address.clone()),
            bluer::ErrorKind::InvalidName(address.clone()),
            bluer::ErrorKind::Internal(bluer::InternalErrorKind::DBus(address)),
        ];

        for kind in kinds {
            assert_eq!(error_label(&bluer_error(kind, "")), "other");
        }
    }

    #[test]
    fn every_label_in_the_allow_list_is_a_distinct_plain_phrase() {
        let mut seen = std::collections::HashSet::new();

        for (kind, label) in LABELS {
            assert_ne!(
                *label, "other",
                "the allow-list must not name the catch-all"
            );
            assert!(
                label.chars().all(|c| c.is_ascii_lowercase() || c == ' '),
                "the label {label:?} is not lowercase letters and spaces"
            );
            assert!(seen.insert(*label), "the label {label:?} is used twice");
            assert_eq!(error_label(&bluer_error(kind.clone(), "")), *label);
        }
    }

    #[test]
    fn every_data_free_error_kind_has_its_own_label() {
        let kinds = [
            bluer::ErrorKind::AlreadyConnected,
            bluer::ErrorKind::AlreadyExists,
            bluer::ErrorKind::AuthenticationCanceled,
            bluer::ErrorKind::AuthenticationFailed,
            bluer::ErrorKind::AuthenticationRejected,
            bluer::ErrorKind::AuthenticationTimeout,
            bluer::ErrorKind::ConnectionAttemptFailed,
            bluer::ErrorKind::DoesNotExist,
            bluer::ErrorKind::Failed,
            bluer::ErrorKind::InProgress,
            bluer::ErrorKind::InvalidArguments,
            bluer::ErrorKind::InvalidLength,
            bluer::ErrorKind::NotAvailable,
            bluer::ErrorKind::NotAuthorized,
            bluer::ErrorKind::NotReady,
            bluer::ErrorKind::NotSupported,
            bluer::ErrorKind::NotPermitted,
            bluer::ErrorKind::InvalidOffset,
            bluer::ErrorKind::ServicesUnresolved,
            bluer::ErrorKind::NotRegistered,
            bluer::ErrorKind::NotificationSessionStopped,
            bluer::ErrorKind::IndicationUnconfirmed,
            bluer::ErrorKind::NotFound,
            bluer::ErrorKind::AdvertisementMonitorRejected,
            bluer::ErrorKind::DiscoveryActive,
        ];

        for (index, kind) in kinds.into_iter().enumerate() {
            assert_ne!(
                error_label(&bluer_error(kind, "")),
                "other",
                "the data-free kind at position {index} has no label of its own"
            );
        }
    }
}
