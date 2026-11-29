//! The trainer button in the header bar, and the link to the trainer behind it. The status owns the scan, the connection and the readings, and it sends the dialog a fresh view whenever one of them changes. Every backend call runs on relm4's tokio runtime, and every task it starts is held in `Tasks`, so that dropping the status stops them all.

use std::fmt;
use std::sync::Arc;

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

/// What the trainer status starts from: the backend, and the trainer remembered in the settings file, which it connects to at once.
pub struct TrainerStatusInit {
    pub backend: Arc<dyn TrainerBackend>,
    pub remembered: Option<RememberedTrainer>,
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

/// What the trainer status tells the main window.
#[derive(Debug)]
pub enum TrainerStatusOutput {
    /// The trainer to remember in the settings file, or None to forget it.
    Remember(Option<RememberedTrainer>),
    /// A trainer is connected, and a ride may send it commands.
    Connected(ConnectedTrainer),
    /// The rider ended the link, by Disconnect or Forget trainer.
    Disconnected,
    /// The trainer dropped the link on its own. A running ride reconnects to it, so the trainer is named.
    Lost(DiscoveredTrainer),
    /// A reconnect that a ride asked for failed. Nothing is shown, because the ride tries again.
    ReconnectFailed,
}

/// What the trainer status reacts to. The generation numbers let it ignore a message from a link or scan that has since been replaced.
#[derive(Debug)]
pub enum TrainerStatusInput {
    /// The rider pressed the header button.
    OpenDialog,
    /// The rider closed the dialog.
    DialogClosed,
    /// The rider chose a trainer from the scan.
    Pick(DiscoveredTrainer),
    /// The rider pressed Disconnect in the dialog.
    Disconnect,
    /// The rider pressed Forget trainer in the dialog.
    Forget,
    /// A ride asked to reconnect to a trainer that was lost. It is ignored while another trainer is connecting or connected.
    Reconnect(DiscoveredTrainer),
    /// A connection attempt finished. `remember` is true for a trainer the rider picked, and false for the reconnect at launch. `retry` is true for a reconnect that a ride asked for.
    Connected {
        generation: u64,
        device: DiscoveredTrainer,
        remember: bool,
        retry: bool,
        result: Result<Link, TrainerError>,
    },
    /// The link reported a change of connection state.
    LinkState {
        generation: u64,
        state: ConnectionState,
    },
    /// The trainer sent a reading.
    Sample { generation: u64, reading: Reading },
    /// The scan saw a trainer.
    Scanned {
        generation: u64,
        device: DiscoveredTrainer,
    },
    /// The scan could not start.
    ScanFailed {
        generation: u64,
        error: TrainerError,
    },
}

/// The tasks the status has started. Dropping them aborts them, which also stops a scan, because the scan is dropped with its task.
#[derive(Default)]
pub struct Tasks {
    scan: Option<relm4::JoinHandle<()>>,
    connect: Option<relm4::JoinHandle<()>>,
    link: Vec<relm4::JoinHandle<()>>,
    disconnect: Option<relm4::JoinHandle<()>>,
}

impl Tasks {
    fn stop_scan(&mut self) {
        if let Some(task) = self.scan.take() {
            task.abort();
        }
    }

    fn stop_link(&mut self) {
        for task in self.link.drain(..) {
            task.abort();
        }
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        self.stop_scan();
        self.stop_link();
        for task in [self.connect.take(), self.disconnect.take()]
            .into_iter()
            .flatten()
        {
            task.abort();
        }
    }
}

/// The trainer button, and the state behind it.
pub struct TrainerStatus {
    backend: Arc<dyn TrainerBackend>,
    input: relm4::Sender<TrainerStatusInput>,
    button: gtk::Button,
    status: Status,
    error: Option<TrainerError>,
    reading: Option<Reading>,
    found: Vec<DiscoveredTrainer>,
    /// Counts the links. A message from an earlier link carries an older number and is ignored.
    generation: u64,
    /// Counts the scans in the same way.
    scan_generation: u64,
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
        let mut model = TrainerStatus {
            backend: init.backend,
            input: sender.input_sender().clone(),
            button: root.clone(),
            status: Status::Disconnected,
            error: None,
            reading: None,
            found: Vec::new(),
            generation: 0,
            scan_generation: 0,
            trainer: None,
            dialog: None,
            tasks: Tasks::default(),
        };
        if let Some(remembered) = init.remembered {
            model.connect(
                DiscoveredTrainer {
                    id: TrainerId::new(remembered.id),
                    name: remembered.name,
                },
                false,
                false,
            );
        }
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        match message {
            TrainerStatusInput::OpenDialog => self.open_dialog(),
            TrainerStatusInput::DialogClosed => {
                self.dialog = None;
                self.stop_scan();
            }
            TrainerStatusInput::Pick(device) => {
                if matches!(self.status, Status::Disconnected) {
                    self.connect(device, true, false);
                }
            }
            TrainerStatusInput::Disconnect => self.drop_link(&sender),
            TrainerStatusInput::Forget => {
                let _ = sender.output(TrainerStatusOutput::Remember(None));
                self.drop_link(&sender);
            }
            TrainerStatusInput::Reconnect(device) => {
                if matches!(self.status, Status::Disconnected) && self.trainer.is_none() {
                    self.connect(device, false, true);
                }
            }
            TrainerStatusInput::Connected {
                generation,
                device,
                remember,
                retry,
                result,
            } => {
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok(link) => {
                        if retry {
                            log::info!("the trainer reconnected");
                        } else {
                            log::info!("the trainer connected");
                        }
                        if remember {
                            let _ = sender.output(TrainerStatusOutput::Remember(Some(
                                RememberedTrainer {
                                    id: device.id.as_str().to_owned(),
                                    name: device.name.clone(),
                                },
                            )));
                        }
                        let connected = ConnectedTrainer(link.trainer.clone());
                        self.status = Status::Connected(device);
                        self.error = None;
                        self.stop_scan();
                        self.watch(link, generation);
                        let _ = sender.output(TrainerStatusOutput::Connected(connected));
                    }
                    Err(error) => {
                        if retry {
                            log::warn!("could not reconnect to the trainer: {error}");
                        } else {
                            log::warn!("could not connect to the trainer: {error}");
                        }
                        self.status = Status::Disconnected;
                        if retry {
                            let _ = sender.output(TrainerStatusOutput::ReconnectFailed);
                        } else {
                            self.error = Some(error);
                        }
                        self.restart_scan_if_open();
                    }
                }
            }
            TrainerStatusInput::LinkState { generation, state } => {
                let lost = matches!(
                    state,
                    ConnectionState::Disconnected | ConnectionState::Dropped
                );
                if generation == self.generation && lost && self.trainer.is_some() {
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
            TrainerStatusInput::Scanned { generation, device } => {
                if generation == self.scan_generation
                    && !self.found.iter().any(|known| known.id == device.id)
                {
                    self.found.push(device);
                }
            }
            TrainerStatusInput::ScanFailed { generation, error } => {
                if generation == self.scan_generation {
                    self.error = Some(error);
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
        View {
            status: self.status.clone(),
            error: self.error.clone(),
            reading: self.reading,
            found: self.found.clone(),
        }
    }

    /// Sends the dialog the current state, if the dialog is open.
    fn refresh(&self) {
        if let Some(dialog) = &self.dialog {
            dialog.emit(TrainerDialogInput::Show(self.snapshot()));
        }
    }

    /// Opens the dialog over the header button. A scan starts only while no trainer is connected, so an open dialog on a connected trainer scans nothing.
    fn open_dialog(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        if matches!(self.status, Status::Disconnected) {
            self.start_scan();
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

    /// Starts a scan when the dialog is open and no trainer is connected or connecting.
    fn restart_scan_if_open(&mut self) {
        if self.dialog.is_some() && matches!(self.status, Status::Disconnected) {
            self.start_scan();
        }
    }

    /// Starts a scan, replacing any scan that is running. A scan that is replaced keeps its last error until the rider picks a trainer.
    fn start_scan(&mut self) {
        self.stop_scan();
        self.found.clear();
        let generation = self.scan_generation;
        let backend = Arc::clone(&self.backend);
        let input = self.input.clone();
        self.tasks.scan = Some(relm4::spawn(async move {
            match backend.scan().await {
                Ok(mut scan) => {
                    while let Some(device) = scan.next().await {
                        let message = TrainerStatusInput::Scanned { generation, device };
                        if input.send(message).is_err() {
                            break;
                        }
                    }
                }
                Err(error) => {
                    let _ = input.send(TrainerStatusInput::ScanFailed { generation, error });
                }
            }
        }));
    }

    /// Ends the running scan, and makes its pending messages stale.
    fn stop_scan(&mut self) {
        self.scan_generation += 1;
        self.tasks.stop_scan();
    }

    /// Starts a connection to `device`. Picking a trainer stops the scan first, and clears the last error. `retry` marks a reconnect that a ride asked for.
    fn connect(&mut self, device: DiscoveredTrainer, remember: bool, retry: bool) {
        if retry {
            log::info!("reconnecting to the trainer");
        } else {
            log::info!("connecting to the trainer");
        }
        self.stop_scan();
        self.generation += 1;
        self.tasks.stop_link();
        self.error = None;
        self.reading = None;
        self.trainer = None;
        self.status = Status::Connecting(device.clone());
        let generation = self.generation;
        let backend = Arc::clone(&self.backend);
        let input = self.input.clone();
        self.tasks.connect = Some(relm4::spawn(async move {
            let result = backend.connect(&device.id).await.map(Link::new);
            let _ = input.send(TrainerStatusInput::Connected {
                generation,
                device,
                remember,
                retry,
                result,
            });
        }));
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

    /// Ends the link in place. Its messages are ignored from now on, and its trainer is disconnected in the background. Returns whether a trainer was connected.
    fn end_link(&mut self) -> bool {
        self.generation += 1;
        self.tasks.stop_link();
        self.status = Status::Disconnected;
        self.reading = None;
        self.error = None;
        let Some(trainer) = self.trainer.take() else {
            return false;
        };
        self.tasks.disconnect = Some(relm4::spawn(async move {
            let _ = trainer.disconnect().await;
        }));
        true
    }

    /// Drops the link the rider chose to end. A `Disconnected` output goes to the main window if there was a trainer, and a scan starts if the dialog is open.
    fn drop_link(&mut self, sender: &ComponentSender<Self>) {
        if self.end_link() {
            let _ = sender.output(TrainerStatusOutput::Disconnected);
        }
        self.restart_scan_if_open();
    }

    /// Ends a link that the trainer dropped on its own. A `Lost` output names the trainer, so a running ride can reconnect to it, and a scan starts if the dialog is open.
    fn lose_link(&mut self, sender: &ComponentSender<Self>) {
        if let Status::Connected(device) = &self.status {
            let device = device.clone();
            log::warn!("the trainer dropped the connection");
            self.end_link();
            let _ = sender.output(TrainerStatusOutput::Lost(device));
        }
        self.restart_scan_if_open();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flywheel_trainer::Features;
    use flywheel_trainer::fake::FakeTrainer;

    fn trainer() -> Arc<dyn Trainer> {
        Arc::new(FakeTrainer::new(Features::default()))
    }

    #[test]
    fn a_link_shows_nothing_of_its_trainer_in_debug_output() {
        let link = Link::new(trainer());

        assert_eq!(format!("{link:?}"), "Link(<redacted>)");
        assert_eq!(format!("{link:#?}"), "Link(<redacted>)");
    }

    #[test]
    fn a_connected_trainer_shows_nothing_of_itself_in_debug_output_alone_or_inside_an_output() {
        let connected = ConnectedTrainer(trainer());

        assert_eq!(format!("{connected:?}"), "ConnectedTrainer(<redacted>)");
        assert_eq!(
            format!("{:?}", TrainerStatusOutput::Connected(connected)),
            "Connected(ConnectedTrainer(<redacted>))"
        );
    }
}
