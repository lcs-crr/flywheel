//! The ride as the app runs it: the clock that a ride reads, the queue that sends the trainer its commands in order, the session that ties the clock to the ride, and the reason a workout cannot be ridden yet.

use std::sync::Arc;
use std::time::{Duration, Instant};

use flywheel_core::{Ftp, Ride, RideCommand, Workout, plan};
use flywheel_trainer::{Feature, Features, Trainer, TrainerError};
use relm4::tokio::sync::{mpsc, oneshot};

/// The reason shown when no trainer is connected.
pub const NO_TRAINER: &str = "Connect a trainer to ride this workout.";
/// The reason shown when the FTP is not known yet.
pub const NO_FTP: &str = "Set your FTP in Preferences to ride this workout.";
/// The reason shown when the trainer cannot simulate a road, which a free-ride block needs.
pub const NO_SIMULATION: &str =
    "This trainer cannot do simulation mode, which a free-ride block needs.";

/// Where a ride gets its time. The app reads the system's monotonic clock, and the tests move a clock by hand.
pub trait RideClock: Send + Sync {
    /// The time since the clock started. It never goes back.
    fn now(&self) -> Duration;
}

/// The clock of the app, which counts from the moment it was made.
pub struct MonotonicClock {
    origin: Instant,
}

impl MonotonicClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl RideClock for MonotonicClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// One step of the queue: a command for the trainer, or a marker that is answered once the commands before it have been sent.
enum Item {
    Command(RideCommand),
    Flushed(oneshot::Sender<()>),
}

/// Sends the trainer its commands one after another, in the order they were queued, on relm4's runtime. Each command is noted in diagnostics as it is sent, and a command that the trainer refuses is reported as a diagnostic, and the ride goes on.
pub struct CommandQueue {
    sender: mpsc::UnboundedSender<Item>,
}

impl CommandQueue {
    /// A queue for `trainer`. Its task runs until the queue is dropped and every command before that has been sent.
    pub fn new(trainer: Arc<dyn Trainer>) -> Self {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        relm4::spawn(async move {
            while let Some(item) = receiver.recv().await {
                match item {
                    Item::Command(command) => {
                        log::info!("sending {command:?} to the trainer");
                        if let Err(error) = send_command(trainer.as_ref(), command).await {
                            log::warn!("the trainer did not take {command:?}: {error}");
                        }
                    }
                    Item::Flushed(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Self { sender }
    }

    /// Queues `commands` behind the ones already queued.
    pub fn send(&self, commands: Vec<RideCommand>) {
        for command in commands {
            let _ = self.sender.send(Item::Command(command));
        }
    }

    /// A receiver that resolves once every command queued so far has been sent to the trainer.
    pub fn flushed(&self) -> oneshot::Receiver<()> {
        let (done, flushed) = oneshot::channel();
        let _ = self.sender.send(Item::Flushed(done));
        flushed
    }
}

/// The trainer call that a command makes. Start and Resume both start the trainer, and a target is in watts, which the trainer takes as a 16-bit number.
async fn send_command(trainer: &dyn Trainer, command: RideCommand) -> Result<(), TrainerError> {
    match command {
        RideCommand::Start | RideCommand::Resume => trainer.start().await,
        RideCommand::SetTargetWatts(watts) => {
            trainer
                .set_target_power(u16::try_from(watts).unwrap_or(u16::MAX))
                .await
        }
        RideCommand::SetSimulationGrade(percent) => trainer.set_simulation_grade(percent).await,
        RideCommand::Pause => trainer.pause().await,
        RideCommand::Stop => trainer.stop().await,
    }
}

/// A ride on a clock. The clock moves the ride only when the session syncs it: the page does so on a timer, and before each pause and resume. Time that passes while the ride is paused is therefore dropped, and the time before a pause still counts.
pub struct Session {
    ride: Ride,
    clock: Arc<dyn RideClock>,
    queue: CommandQueue,
    /// The clock reading at the last sync.
    synced_at: Duration,
}

impl Session {
    pub fn new(ride: Ride, clock: Arc<dyn RideClock>, queue: CommandQueue) -> Self {
        Self {
            ride,
            clock,
            queue,
            synced_at: Duration::ZERO,
        }
    }

    /// The ride, as the session has moved it so far.
    pub fn ride(&self) -> &Ride {
        &self.ride
    }

    /// Starts the countdown from the clock's current reading.
    pub fn start(&mut self) {
        self.synced_at = self.clock.now();
        let commands = self.ride.start();
        self.queue.send(commands);
    }

    /// Gives the ride the time that passed since the last sync.
    pub fn tick(&mut self) {
        let now = self.clock.now();
        let by = now.saturating_sub(self.synced_at);
        self.synced_at = now;
        let commands = self.ride.advance(by);
        self.queue.send(commands);
    }

    /// Counts the time up to now, then pauses the ride and the trainer.
    pub fn pause(&mut self) {
        self.tick();
        let commands = self.ride.pause();
        self.queue.send(commands);
    }

    /// Drops the time that passed while paused, then resumes the ride and the trainer.
    pub fn resume(&mut self) {
        self.tick();
        let commands = self.ride.resume();
        self.queue.send(commands);
    }

    /// Ends the ride. The trainer is told to stop once, and not again.
    pub fn stop(&mut self) {
        let commands = self.ride.stop();
        self.queue.send(commands);
    }

    /// A receiver that resolves once the trainer has taken every command queued so far.
    pub fn flushed(&self) -> oneshot::Receiver<()> {
        self.queue.flushed()
    }

    /// The clock's reading now, which a retry to reconnect a lost trainer is timed by.
    pub fn now(&self) -> Duration {
        self.clock.now()
    }

    /// Sends the commands from now on to `queue`, which is the queue of the trainer that replaced a lost one. The new trainer is not started on its own: it takes the commands that the ride sends next, such as the Resume that the rider presses.
    pub fn switch_trainer(&mut self, queue: CommandQueue) {
        self.queue = queue;
    }
}

/// The rider's changes to a ride in progress. Each counts the time up to now first, so the time before the change keeps the old block and intensity.
impl Session {
    /// Skips the rest of the block being ridden, and starts the next one.
    pub fn skip_block(&mut self) {
        self.tick();
        let commands = self.ride.skip_block();
        self.queue.send(commands);
    }

    /// Advances an open-ended step to the next planned step.
    pub fn advance_step(&mut self) {
        self.tick();
        let commands = self.ride.advance_step();
        self.queue.send(commands);
    }

    /// Raises the intensity of this ride by 5%.
    pub fn nudge_up(&mut self) {
        self.tick();
        let commands = self.ride.nudge_up();
        self.queue.send(commands);
    }

    /// Lowers the intensity of this ride by 5%.
    pub fn nudge_down(&mut self) {
        self.tick();
        let commands = self.ride.nudge_down();
        self.queue.send(commands);
    }

    /// Raises the road grade of this free ride by 1%.
    pub fn grade_up(&mut self) {
        self.tick();
        let commands = self.ride.grade_up();
        self.queue.send(commands);
    }

    /// Lowers the road grade of this free ride by 1%.
    pub fn grade_down(&mut self) {
        self.tick();
        let commands = self.ride.grade_down();
        self.queue.send(commands);
    }
}

/// Why a workout cannot be ridden, or None when it can. The trainer is checked first, then the plan of the workout, then the simulation a free ride needs, then the FTP.
pub fn blocked_reason(
    workout: &Workout,
    trainer: Option<Features>,
    ftp: Option<Ftp>,
) -> Option<String> {
    let Some(features) = trainer else {
        return Some(NO_TRAINER.to_owned());
    };
    let plan = match plan(workout) {
        Ok(plan) => plan,
        Err(error) => return Some(error.to_string()),
    };
    if plan.needs_simulation() && !features.supports(Feature::SimulationParameters) {
        return Some(NO_SIMULATION.to_owned());
    }
    if ftp.is_none() {
        return Some(NO_FTP.to_owned());
    }
    None
}
