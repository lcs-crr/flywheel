//! The FTP tests: the protocols that a built-in workout is ridden as. A test says which blocks of its ride are scored, how its power becomes a new FTP, and when a ride ends on a sustained shortfall.
//!
//! The score of the ramp test is 75% of the best minute of the ride, rounded half up to whole watts. The score is an FTP only when it is in the valid range of `Ftp`, and otherwise there is no result. The 20-minute test scores 95% of the average power of its effort the same way, and only a ride that reaches the end of its effort, and is neither stopped nor voided, can score. The 8-minute test scores 90% of the better of its two efforts' average powers by the same rule, and only a ride that reaches the end of its second effort can score.
//!
//! The 20-minute and 8-minute tests are the Carmichael Training Systems (CTS) field test. The method is the CTS one: https://trainright.com/ftp-tests-how-to-perform-20-minute-8-minute-and-ramp-tests/ (overview) and https://trainright.com/cycling-field-test/ (detailed instructions). The factor of 0.90 for the 8-minute test is from those CTS pages. The CTS pages do not say whether a self-run test takes the better or the mean of its two efforts, and this app takes the better, as the 8-minute test's rules say.
//!
//! The shortfall tracker ends a test when the rider's power stays below 75% of the step's target for 10 seconds. The first 5 seconds after each step change are not counted, because the new target needs time to be reached. The warm-up is never counted.

use std::time::Duration;

use crate::{Block, Ftp, PowerLog, Workout};

/// The share of a step's target that the rider's power must reach, in whole percent. Below it is a shortfall.
pub const SHORTFALL_RATIO_PERCENT: u32 = 75;
/// How long the power must stay below the share before the test ends, in seconds.
pub const SHORTFALL_SECONDS: u64 = 10;
/// How long after a step change the power is not counted, in seconds.
pub const STEP_GRACE_SECONDS: u64 = 5;

/// The share of the best minute that becomes the FTP of a ramp test, in whole percent.
const RAMP_SCORE_PERCENT: u64 = 75;
/// The share of the effort's average power that becomes the FTP of the 20-minute test, in whole percent.
const TWENTY_SCORE_PERCENT: u64 = 95;
/// The share of the better effort's average power that becomes the FTP of the 8-minute test, in whole percent.
const EIGHT_SCORE_PERCENT: u64 = 90;

/// An FTP test that a built-in workout is ridden as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpTest {
    /// The ramp test: a warm-up, then steps that rise each minute until the rider cannot keep up.
    Ramp,
    /// The 20-minute test: a warm-up, then one free effort whose average power sets the FTP.
    TwentyMinute,
    /// The 8-minute test: a warm-up and a routine, then two free efforts of 8 minutes with a recovery between them, and the better effort's average power sets the FTP.
    EightMinute,
}

/// A stretch of a test's ride that is scored, in ride time. It includes `start` and excludes `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effort {
    /// The ride time at which the effort begins.
    pub start: Duration,
    /// The ride time at which the effort ends.
    pub end: Duration,
}

/// How a ride ended, as far as its FTP test is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestOutcome {
    /// The ride ran on to `elapsed` on the ride clock without being stopped or voided.
    Ran {
        /// The ride time at which the ride ended.
        elapsed: Duration,
    },
    /// The rider stopped the ride before it ended.
    Stopped,
    /// The rider paused during an effort, which voids the test.
    Voided,
}

/// The result of a test that scores: the power it measured, and the FTP that the power gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    /// The measured power in watts: the best minute of a ramp test, or the average of the effort of an effort test, which for the 8-minute test is its better effort.
    pub measured: u32,
    /// The FTP that the measured power gives, in the valid range of `Ftp`.
    pub ftp: Ftp,
}

impl FtpTest {
    /// The share of the measured power that becomes the FTP, in whole percent: 75 for the ramp test, 95 for the 20-minute test and 90 for the 8-minute test.
    pub fn score_percent(self) -> u64 {
        match self {
            FtpTest::Ramp => RAMP_SCORE_PERCENT,
            FtpTest::TwentyMinute => TWENTY_SCORE_PERCENT,
            FtpTest::EightMinute => EIGHT_SCORE_PERCENT,
        }
    }

    /// The efforts of the test's workout, in ride time: the free-ride blocks, which are the parts of an effort test that are scored. The 20-minute test has one, after its warm-up, and the 8-minute test has two, the first after its warm-up and routine and the second after its recovery. The ramp test has none, because it scores its steps.
    pub fn efforts(self, workout: &Workout) -> Vec<Effort> {
        match self {
            FtpTest::Ramp => Vec::new(),
            FtpTest::TwentyMinute | FtpTest::EightMinute => {
                let mut start = Duration::ZERO;
                let mut efforts = Vec::new();
                for block in &workout.blocks {
                    let end = start + Duration::from_secs(u64::from(block.duration_secs()));
                    if matches!(block, Block::FreeRide { .. }) {
                        efforts.push(Effort { start, end });
                    }
                    start = end;
                }
                efforts
            }
        }
    }

    /// Whether `elapsed` on the ride clock is inside one of the test's efforts.
    pub fn in_effort(self, workout: &Workout, elapsed: Duration) -> bool {
        self.efforts(workout)
            .iter()
            .any(|effort| effort.start <= elapsed && elapsed < effort.end)
    }

    /// Whether the block at `index` of the test's workout counts towards the score. The ramp test scores its steps, after the warm-up. An effort test keeps the power of every block, and `efforts` picks out the part that is scored.
    pub fn scores_block(self, index: usize) -> bool {
        match self {
            FtpTest::Ramp => index >= 1,
            FtpTest::TwentyMinute | FtpTest::EightMinute => true,
        }
    }

    /// The FTP that the test's power gives, or None when there is no result. The ramp test takes 75% of the best minute of the log. An effort test needs its workout and outcome, so `result` scores it, and this is None for it.
    pub fn score(self, log: &PowerLog) -> Option<Ftp> {
        match self {
            FtpTest::Ramp => {
                let best = u64::from(log.best_minute()?);
                let watts = (best * self.score_percent() + 50) / 100;
                Ftp::new(i64::try_from(watts).ok()?).ok()
            }
            FtpTest::TwentyMinute | FtpTest::EightMinute => None,
        }
    }

    /// The result of the test's ride: the power it measured and the FTP that it gives, or None when there is no result. The ramp test scores as `score` does, whatever the outcome. An effort test needs a ride that ran to the end of its last effort, and then takes its score percent of the best effort's average power, rounded half up to whole watts. An effort with no readings is left out, so the best of the efforts that have readings counts, and there is no result only when none of them has readings.
    pub fn result(self, workout: &Workout, log: &PowerLog, outcome: TestOutcome) -> Option<Score> {
        match self {
            FtpTest::Ramp => Some(Score {
                measured: log.best_minute()?,
                ftp: self.score(log)?,
            }),
            FtpTest::TwentyMinute | FtpTest::EightMinute => {
                let TestOutcome::Ran { elapsed } = outcome else {
                    return None;
                };
                let efforts = self.efforts(workout);
                let last_end = efforts.iter().map(|effort| effort.end).max()?;
                if elapsed < last_end {
                    return None;
                }
                let measured = efforts
                    .iter()
                    .filter_map(|effort| log.average_between(effort.start, effort.end))
                    .max()?;
                let watts = (u64::from(measured) * self.score_percent() + 50) / 100;
                let ftp = Ftp::new(i64::try_from(watts).ok()?).ok()?;
                Some(Score { measured, ftp })
            }
        }
    }
}

/// The shortfall of a ride: whether the rider's power has stayed below the step's target for long enough to end the test.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Shortfall {
    /// The step that the last observation was in, and None while in the warm-up.
    step: Option<usize>,
    /// The ride time at which the current step began.
    step_started: Duration,
    /// The ride time at which the power first went below the share of the target, and has stayed there since.
    below_since: Option<Duration>,
}

impl Shortfall {
    /// A tracker with nothing observed yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one observation: the ride time `at`, the step that is ridden (None in a part that is not counted, such as the warm-up), its target in watts, and the rider's power in watts, which is 0 when there is no reading. Returns true when the power has been a shortfall for the whole of `SHORTFALL_SECONDS`, which ends the test.
    pub fn observe(
        &mut self,
        at: Duration,
        step: Option<usize>,
        target_watts: u32,
        power_watts: u32,
    ) -> bool {
        let Some(step) = step else {
            self.step = None;
            self.below_since = None;
            return false;
        };
        if self.step != Some(step) {
            self.step = Some(step);
            self.step_started = at;
            self.below_since = None;
        }
        if at < self.step_started + Duration::from_secs(STEP_GRACE_SECONDS) {
            return false;
        }
        let below = u64::from(power_watts) * 100
            < u64::from(target_watts) * u64::from(SHORTFALL_RATIO_PERCENT);
        if !below {
            self.below_since = None;
            return false;
        }
        let since = *self.below_since.get_or_insert(at);
        at.saturating_sub(since) >= Duration::from_secs(SHORTFALL_SECONDS)
    }

    /// Forgets the shortfall in progress. The ride calls it at each pause and at each resume, so the count starts again.
    pub fn reset(&mut self) {
        self.below_since = None;
    }
}
