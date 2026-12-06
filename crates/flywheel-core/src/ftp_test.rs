//! The FTP test: the protocol that a built-in workout is ridden as, how its power becomes a new FTP, and when a ride ends on a sustained shortfall.
//!
//! The score of the ramp test is 75% of the best minute of the ride, rounded half up to whole watts. The score is an FTP only when it is in the valid range of `Ftp`, and otherwise there is no result.
//!
//! The shortfall tracker ends a test when the rider's power stays below 75% of the step's target for 10 seconds. The first 5 seconds after each step change are not counted, because the new target needs time to be reached. The warm-up is never counted.

use std::time::Duration;

use crate::{Ftp, PowerLog};

/// The share of a step's target that the rider's power must reach, in whole percent. Below it is a shortfall.
pub const SHORTFALL_RATIO_PERCENT: u32 = 75;
/// How long the power must stay below the share before the test ends, in seconds.
pub const SHORTFALL_SECONDS: u64 = 10;
/// How long after a step change the power is not counted, in seconds.
pub const STEP_GRACE_SECONDS: u64 = 5;

/// The share of the best minute that becomes the FTP of a ramp test, in whole percent.
const RAMP_SCORE_PERCENT: u64 = 75;

/// The FTP test protocol that a built-in workout is ridden as. Only the ramp test ships today; a second protocol can add its own variant and scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpTest {
    /// The ramp test: a warm-up, then steps that rise each minute until the rider cannot keep up.
    Ramp,
}

/// The result of a test that scores: the power it measured and the FTP that the power gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    /// The power that the test measured, in watts: the best minute of a ramp test.
    pub measured: u32,
    /// The FTP that the measured power gives, in the valid range of `Ftp`.
    pub ftp: Ftp,
}

impl FtpTest {
    /// The share of the measured power that becomes the FTP, in whole percent.
    pub fn score_percent(self) -> u64 {
        match self {
            FtpTest::Ramp => RAMP_SCORE_PERCENT,
        }
    }

    /// Whether the block at `index` of the test's workout counts towards the score. The ramp test scores its steps, after the warm-up.
    pub fn scores_block(self, index: usize) -> bool {
        match self {
            FtpTest::Ramp => index >= 1,
        }
    }

    /// The result of the test's power, or None when there is no result. The ramp test takes 75% of the best minute of the log.
    pub fn score(self, log: &PowerLog) -> Option<Score> {
        let measured = log.best_minute()?;
        let watts = (u64::from(measured) * self.score_percent() + 50) / 100;
        let ftp = Ftp::new(i64::try_from(watts).ok()?).ok()?;
        Some(Score { measured, ftp })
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
