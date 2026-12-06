//! The header trainer button and Flywheel’s control of the selected trainer over its existing Bluetooth link.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use relm4::tokio::time::{Instant, MissedTickBehavior, interval};

use adw::prelude::*;
use flywheel_core::RememberedTrainer;
use flywheel_trainer::{
    ConnectionState, DiscoveredTrainer, Reading, Trainer, TrainerBackend, TrainerError, TrainerId,
};
use relm4::prelude::*;
use relm4::tokio::sync::broadcast::error::RecvError;
use relm4::tokio::sync::{broadcast, watch};

use crate::trainer_dialog::{TrainerDialog, TrainerDialogInput, TrainerDialogOutput, View};

/// Where the link to the trainer stands, and which trainer it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Disconnected,
    Connecting(DiscoveredTrainer),
    Connected(DiscoveredTrainer),
}

/// A connected trainer, with the receivers that were subscribed as soon as it connected. Subscribing at that point means that no reading is lost before the status starts forwarding them.
pub struct Link {
    trainer: Arc<dyn Trainer>,
    readings: broadcast::Receiver<Reading>,
    state: watch::Receiver<ConnectionState>,
}

impl Link {
    fn new(trainer: Arc<dyn Trainer>) -> Self {
        let readings = trainer.readings();
        let state = trainer.connection_state();
        Self {
            trainer,
            readings,
            state,
        }
    }
}

/// The trainer is not shown in debug output, because its ID is a Bluetooth address on real hardware.
impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Link(<redacted>)")
    }
}

/// Reads the system's device list without starting Bluetooth discovery.
const TRAINER_LIST_INTERVAL: Duration = Duration::from_millis(500);
/// An available trainer can briefly refuse control while it is coming back.
const RIDE_ATTACH_RETRY: Duration = Duration::from_secs(2);

/// The backend and the rider's saved trainer choices.
pub struct TrainerStatusInit {
    pub backend: Arc<dyn TrainerBackend>,
    pub remembered: Option<RememberedTrainer>,
    pub history: Vec<RememberedTrainer>,
}

/// A connected trainer, handed to the main window so that a ride can send it commands. Like `Link`, it is not shown in debug output.
#[derive(Clone)]
pub struct ConnectedTrainer(Arc<dyn Trainer>);

impl ConnectedTrainer {
    /// The trainer, for a ride to send its commands to.
    pub fn trainer(&self) -> Arc<dyn Trainer> {
        self.0.clone()
    }
}

impl fmt::Debug for ConnectedTrainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ConnectedTrainer(<redacted>)")
    }
}

/// Why Flywheel requests control over an existing Bluetooth link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Picked,
    Remembered,
    ReturningToRide,
}

#[derive(Debug)]
pub enum TrainerStatusOutput {
    SaveChoices {
        remembered: Option<RememberedTrainer>,
        history: Vec<RememberedTrainer>,
    },
    Connected(ConnectedTrainer),
    Disconnected,
    Lost,
}

#[derive(Debug)]
pub enum TrainerStatusInput {
    OpenDialog,
    DialogClosed,
    Pick(DiscoveredTrainer),
    Disconnect,
    Forget,
    RideActive(bool),
    Available {
        started_at: Instant,
        result: Result<Vec<DiscoveredTrainer>, TrainerError>,
    },
    Connected {
        generation: u64,
        device: DiscoveredTrainer,
        selection: Selection,
        result: Result<Link, TrainerError>,
    },
    LinkState {
        generation: u64,
        state: ConnectionState,
    },
    Sample {
        generation: u64,
        reading: Reading,
    },
}

#[derive(Default)]
struct Tasks {
    available: Option<relm4::JoinHandle<()>>,
    connect: Option<relm4::JoinHandle<()>>,
    link: Vec<relm4::JoinHandle<()>>,
    disconnect: Option<relm4::JoinHandle<()>>,
}

impl Tasks {
    fn stop_link(&mut self) {
        for task in self.link.drain(..) {
            task.abort();
        }
    }

    fn cancel_connect(&mut self) {
        if let Some(task) = self.connect.take() {
            task.abort();
        }
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        self.stop_link();
        self.cancel_connect();
        for task in [self.available.take(), self.disconnect.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
    }
}

/// The trainer a paused ride is waiting for, with the earliest time Flywheel will ask for control again.
struct RideReconnect {
    id: TrainerId,
    retry_at: Instant,
}

pub struct TrainerStatus {
    backend: Arc<dyn TrainerBackend>,
    input: relm4::Sender<TrainerStatusInput>,
    button: gtk::Button,
    status: Status,
    error: Option<TrainerError>,
    availability_error: Option<TrainerError>,
    reading: Option<Reading>,
    available: Vec<DiscoveredTrainer>,
    checking: bool,
    remembered: Option<RememberedTrainer>,
    history: Vec<RememberedTrainer>,
    /// A remembered trainer is tried once on each system connection.
    tried_remembered: bool,
    /// An explicit stop takes effect for this launch, until the rider picks a trainer.
    manual_selection_required: bool,
    ride_active: bool,
    ride_reconnect: Option<RideReconnect>,
    /// A message from an earlier FTMS session carries an older number and is ignored.
    generation: u64,
    /// When the current FTMS session attached, so a listing that started earlier cannot end it.
    attached_at: Option<Instant>,
    /// When the last link loss happened, so a listing that started before it cannot revive the trainer.
    link_lost_at: Option<Instant>,
    trainer: Option<Arc<dyn Trainer>>,
    dialog: Option<Controller<TrainerDialog>>,
    tasks: Tasks,
}

#[relm4::component(pub)]
impl SimpleComponent for TrainerStatus {
    type Init = TrainerStatusInit;
    type Input = TrainerStatusInput;
    type Output = TrainerStatusOutput;

    view! {
        gtk::Button {
            #[watch]
            set_icon_name: model.icon(),
            #[watch]
            set_tooltip_text: Some(model.tooltip()),
            connect_clicked => TrainerStatusInput::OpenDialog,
        }
    }

    fn init(
        init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let mut history = init.history;
        // A settings file written before trainer history still names the last trainer that worked.
        if let Some(remembered) = &init.remembered
            && !history.iter().any(|entry| entry.id == remembered.id)
        {
            history.insert(0, remembered.clone());
        }
        let mut model = TrainerStatus {
            backend: init.backend,
            input: sender.input_sender().clone(),
            button: root.clone(),
            status: Status::Disconnected,
            error: None,
            availability_error: None,
            reading: None,
            available: Vec::new(),
            checking: true,
            remembered: init.remembered,
            history,
            tried_remembered: false,
            manual_selection_required: false,
            ride_active: false,
            ride_reconnect: None,
            generation: 0,
            attached_at: None,
            link_lost_at: None,
            trainer: None,
            dialog: None,
            tasks: Tasks::default(),
        };
        model.watch_available();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            TrainerStatusInput::OpenDialog => self.open_dialog(),
            TrainerStatusInput::DialogClosed => self.dialog = None,
            TrainerStatusInput::Pick(chosen) => {
                if !self.ride_active
                    && matches!(self.status, Status::Disconnected)
                    && let Some(device) =
                        self.available.iter().find(|device| device.id == chosen.id)
                {
                    self.connect(device.clone(), Selection::Picked);
                }
            }
            TrainerStatusInput::Disconnect => self.stop_using(false, &sender),
            TrainerStatusInput::Forget => self.stop_using(true, &sender),
            TrainerStatusInput::RideActive(active) => self.set_ride_active(active),
            TrainerStatusInput::Available { started_at, result } => {
                self.update_available(started_at, result, &sender)
            }
            TrainerStatusInput::Connected {
                generation,
                device,
                selection,
                result,
            } => {
                if generation != self.generation {
                    return;
                }
                self.finish_connection(device, selection, result, &sender);
            }
            TrainerStatusInput::LinkState { generation, state } => {
                if generation == self.generation
                    && matches!(
                        state,
                        ConnectionState::Disconnected | ConnectionState::Dropped
                    )
                {
                    self.lose_link(&sender);
                }
            }
            TrainerStatusInput::Sample {
                generation,
                reading,
            } => {
                if generation == self.generation && matches!(self.status, Status::Connected(_)) {
                    self.reading = Some(reading);
                }
            }
        }
        self.refresh();
    }
}

impl TrainerStatus {
    /// The icon of the header button for the current state.
    fn icon(&self) -> &'static str {
        match self.status {
            Status::Disconnected => "bluetooth-disabled-symbolic",
            Status::Connecting(_) => "bluetooth-acquiring-symbolic",
            Status::Connected(_) => "bluetooth-active-symbolic",
        }
    }

    /// The tooltip of the header button for the current state.
    fn tooltip(&self) -> &'static str {
        match self.status {
            Status::Disconnected => "Trainer: disconnected",
            Status::Connecting(_) => "Trainer: connecting",
            Status::Connected(_) => "Trainer: connected",
        }
    }

    fn snapshot(&self) -> View {
        let unavailable = self
            .history
            .iter()
            .filter(|entry| {
                !self
                    .available
                    .iter()
                    .any(|device| device.id.as_str() == entry.id)
            })
            .cloned()
            .collect();
        View {
            status: self.status.clone(),
            error: self
                .error
                .clone()
                .or_else(|| self.availability_error.clone()),
            reading: self.reading,
            available: self.available.clone(),
            unavailable,
            checking: self.checking,
            can_stop: !self.ride_active,
        }
    }

    fn refresh(&self) {
        if let Some(dialog) = &self.dialog {
            dialog.emit(TrainerDialogInput::Show(self.snapshot()));
        }
    }

    fn open_dialog(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        let dialog =
            TrainerDialog::builder()
                .launch(self.snapshot())
                .forward(&self.input, |output| match output {
                    TrainerDialogOutput::Pick(device) => TrainerStatusInput::Pick(device),
                    TrainerDialogOutput::Disconnect => TrainerStatusInput::Disconnect,
                    TrainerDialogOutput::Forget => TrainerStatusInput::Forget,
                    TrainerDialogOutput::Closed => TrainerStatusInput::DialogClosed,
                });
        dialog.widget().present(Some(&self.button));
        self.dialog = Some(dialog);
    }

    /// The list stays current even when the picker is closed, so a saved trainer or paused ride can wait for the system link.
    fn watch_available(&mut self) {
        let backend = Arc::clone(&self.backend);
        let input = self.input.clone();
        self.tasks.available = Some(relm4::spawn(async move {
            let mut tick = interval(TRAINER_LIST_INTERVAL);
            tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                let started_at = Instant::now();
                let result = backend.connected_trainers().await;
                if input
                    .send(TrainerStatusInput::Available { started_at, result })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn update_available(
        &mut self,
        started_at: Instant,
        result: Result<Vec<DiscoveredTrainer>, TrainerError>,
        sender: &ComponentSender<Self>,
    ) {
        self.checking = false;
        // A listing that started before the current session attached, or before the link was lost, describes stale state.
        if self
            .attached_at
            .is_some_and(|attached_at| started_at < attached_at)
            || self
                .link_lost_at
                .is_some_and(|lost_at| started_at < lost_at)
        {
            return;
        }
        match result {
            Ok(mut trainers) => {
                trainers.sort_by(|a, b| {
                    a.name
                        .cmp(&b.name)
                        .then_with(|| a.id.as_str().cmp(b.id.as_str()))
                });
                self.available = trainers;
                self.availability_error = None;
                if let Status::Connected(current) = &self.status
                    && !self.available.iter().any(|device| device.id == current.id)
                {
                    self.lose_link(sender);
                }
            }
            Err(error) => {
                // A failed listing says nothing about the trainer's link. Keep the last snapshot and let the link state or a later successful listing decide whether the trainer is gone.
                if self.availability_error.as_ref() != Some(&error) {
                    log::warn!("could not list system-connected trainers: {error}");
                }
                self.availability_error = Some(error);
            }
        }
        self.select_available();
    }

    fn select_available(&mut self) {
        let remembered = self.remembered.as_ref().and_then(|remembered| {
            self.available
                .iter()
                .find(|device| device.id.as_str() == remembered.id)
        });
        if remembered.is_none() {
            self.tried_remembered = false;
        }
        if !matches!(self.status, Status::Disconnected) {
            return;
        }
        if self.ride_active {
            if let Some(recovery) = &self.ride_reconnect
                && Instant::now() >= recovery.retry_at
                && let Some(device) = self
                    .available
                    .iter()
                    .find(|device| device.id == recovery.id)
            {
                self.connect(device.clone(), Selection::ReturningToRide);
            }
        } else if !self.manual_selection_required
            && !self.tried_remembered
            && let Some(device) = remembered
        {
            self.tried_remembered = true;
            self.connect(device.clone(), Selection::Remembered);
        }
    }

    fn set_ride_active(&mut self, active: bool) {
        self.ride_active = active;
        if !active
            && self.ride_reconnect.take().is_some()
            && matches!(self.status, Status::Connecting(_))
        {
            self.generation += 1;
            self.tasks.cancel_connect();
            self.status = Status::Disconnected;
        }
        self.select_available();
    }

    fn connect(&mut self, device: DiscoveredTrainer, selection: Selection) {
        if selection == Selection::ReturningToRide {
            log::info!("reconnecting to the trainer");
        } else {
            log::info!("connecting to the trainer");
        }
        self.generation += 1;
        self.error = None;
        self.reading = None;
        self.attached_at = None;
        self.status = Status::Connecting(device.clone());
        let generation = self.generation;
        let backend = Arc::clone(&self.backend);
        let input = self.input.clone();
        self.tasks.connect = Some(relm4::spawn(async move {
            let result = backend.connect(&device.id).await.map(Link::new);
            let _ = input.send(TrainerStatusInput::Connected {
                generation,
                device,
                selection,
                result,
            });
        }));
    }

    fn finish_connection(
        &mut self,
        device: DiscoveredTrainer,
        selection: Selection,
        result: Result<Link, TrainerError>,
        sender: &ComponentSender<Self>,
    ) {
        let reconnecting = selection == Selection::ReturningToRide;
        match result {
            Ok(link) => {
                if reconnecting {
                    log::info!("the trainer reconnected");
                } else {
                    log::info!("the trainer connected");
                }
                self.ride_reconnect = None;
                self.attached_at = Some(Instant::now());
                let entry = RememberedTrainer {
                    id: device.id.as_str().to_owned(),
                    name: device.name.clone(),
                };
                if selection == Selection::Picked {
                    self.manual_selection_required = false;
                    self.tried_remembered = true;
                    self.remembered = Some(entry.clone());
                }
                self.history.retain(|saved| saved.id != entry.id);
                self.history.insert(0, entry);
                self.save_choices(sender);
                let connected = ConnectedTrainer(link.trainer.clone());
                self.status = Status::Connected(device);
                self.error = None;
                self.watch(link, self.generation);
                let _ = sender.output(TrainerStatusOutput::Connected(connected));
            }
            Err(error) => {
                if reconnecting {
                    log::warn!("could not reconnect to the trainer: {error}");
                    if let Some(recovery) = &mut self.ride_reconnect {
                        recovery.retry_at = Instant::now() + RIDE_ATTACH_RETRY;
                    }
                } else {
                    log::warn!("could not connect to the trainer: {error}");
                }
                self.status = Status::Disconnected;
                self.attached_at = None;
                self.error = Some(error);
            }
        }
    }

    fn save_choices(&self, sender: &ComponentSender<Self>) {
        let _ = sender.output(TrainerStatusOutput::SaveChoices {
            remembered: self.remembered.clone(),
            history: self.history.clone(),
        });
    }

    /// Forwards the readings and the connection state of a new link to the status, under its generation.
    fn watch(&mut self, link: Link, generation: u64) {
        self.tasks.stop_link();
        let Link {
            trainer,
            mut readings,
            mut state,
        } = link;
        let input = self.input.clone();
        self.tasks.link.push(relm4::spawn(async move {
            loop {
                match readings.recv().await {
                    Ok(reading) => {
                        let message = TrainerStatusInput::Sample {
                            generation,
                            reading,
                        };
                        if input.send(message).is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        }));
        let input = self.input.clone();
        self.tasks.link.push(relm4::spawn(async move {
            loop {
                let current = *state.borrow_and_update();
                let message = TrainerStatusInput::LinkState {
                    generation,
                    state: current,
                };
                if input.send(message).is_err() {
                    break;
                }
                if state.changed().await.is_err() {
                    break;
                }
            }
        }));
        self.trainer = Some(trainer);
    }

    fn end_link(&mut self) {
        self.generation += 1;
        self.tasks.stop_link();
        self.status = Status::Disconnected;
        self.attached_at = None;
        self.reading = None;
        self.error = None;
        if let Some(trainer) = self.trainer.take() {
            self.tasks.disconnect = Some(relm4::spawn(async move {
                let _ = trainer.disconnect().await;
            }));
        }
    }

    fn stop_using(&mut self, forget: bool, sender: &ComponentSender<Self>) {
        if self.ride_active {
            return;
        }
        let Status::Connected(device) = &self.status else {
            return;
        };
        if forget {
            self.history.retain(|entry| entry.id != device.id.as_str());
            self.remembered = None;
            self.save_choices(sender);
        }
        self.manual_selection_required = true;
        self.ride_reconnect = None;
        self.end_link();
        let _ = sender.output(TrainerStatusOutput::Disconnected);
    }

    fn lose_link(&mut self, sender: &ComponentSender<Self>) {
        let Status::Connected(device) = &self.status else {
            return;
        };
        let id = device.id.clone();
        log::warn!("the trainer dropped the connection");
        self.available.retain(|device| device.id != id);
        self.tried_remembered = false;
        self.link_lost_at = Some(Instant::now());
        // Record the loss even if the ride-active signal has not arrived yet: the ride may already be pausing, and it must recover when the same trainer returns.
        self.ride_reconnect = Some(RideReconnect {
            id,
            retry_at: Instant::now(),
        });
        self.end_link();
        let _ = sender.output(TrainerStatusOutput::Lost);
    }
}
