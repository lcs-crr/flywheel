//! The built-in workouts: the workouts the app ships, which the library lists in its FTP tests section. A built-in is never saved to disk and cannot be edited. Duplicating one gives an ordinary workout with the same blocks and no test.
//!
//! The ramp test is made of steady blocks in percent of FTP, so riding it already scales it from the rider's FTP. Its warm-up is 5 minutes at 50%, then 1-minute steps from 55% rising 5 points each step to 200%, which is 30 steps. The best minute of a ramp test is about 133% of FTP for a rider whose FTP is right, because the FTP is 75% of that minute, and the range up to 200% leaves headroom for an FTP that was set far too low.
//!
//! The 20-minute test is also scaled from the FTP. Its warm-up is 15 minutes of steady blocks at 55%, 75%, 100% and 50% of FTP, which is deliberately short, because the rider then rides one free effort of 20 minutes at full effort. The effort's average power sets the score, and the warm-up is never counted.
//!
//! The 8-minute test is scaled from the FTP the same way. It is a warm-up and a routine of steady blocks, then two free efforts of 8 minutes with a 10-minute recovery between them. The better effort's average power sets the score, and nothing else is counted. Its method is the Carmichael Training Systems field test, which the FTP tests module cites; the routine's cadence cues cannot be given by this app, so its intervals are stand-ins in percent of FTP.

use uuid::Uuid;

use crate::{Block, FtpTest, LimitError, Workout};

/// How long the warm-up of the ramp test lasts, in seconds.
pub const RAMP_WARM_UP_SECS: u32 = 300;
/// The warm-up's target, in percent of FTP.
pub const RAMP_WARM_UP_PERCENT: u32 = 50;
/// The target of the first step, in percent of FTP.
pub const RAMP_START_PERCENT: u32 = 55;
/// How far each step rises above the one before it, in percentage points of FTP.
pub const RAMP_STEP_PERCENT: u32 = 5;
/// The target of the last step, in percent of FTP.
pub const RAMP_END_PERCENT: u32 = 200;
/// How long each step of the ramp test lasts, in seconds.
pub const RAMP_STEP_SECS: u32 = 60;
/// The stable id of the 20-minute test, which the library and the workspace use to find it.
pub const TWENTY_MINUTE_TEST_ID: &str = "twenty-minute-test";
/// The warm-up of the 20-minute test, as steady blocks of (percent of FTP, seconds), in the order they are ridden. It lasts 15 minutes and is never scored.
pub const TWENTY_WARM_UP: [(u32, u32); 4] = [(55, 600), (75, 120), (100, 60), (50, 120)];
/// How long the free effort of the 20-minute test lasts, in seconds.
pub const TWENTY_EFFORT_SECS: u32 = 1200;
/// The stable id of the 8-minute test, which the library and the workspace use to find it.
pub const EIGHT_MINUTE_TEST_ID: &str = "eight-minute-test";
/// The warm-up of the 8-minute test, as a steady block of (percent of FTP, seconds). It is the first 10 minutes of the test and is never scored.
pub const EIGHT_WARM_UP: (u32, u32) = (55, 600);
/// The routine of the 8-minute test, after its warm-up and before its first effort, as steady blocks of (percent of FTP, seconds) in the order they are ridden. It lasts 13 minutes and is never scored. The CTS routine has cadence and power intervals, which this app cannot ask for, so these blocks stand in for them: 1 minute at 75%, 1 at 50%, 2 at 75%, 1 at 50%, 1 at 110%, 2 at 50%, 1 at 110% and 4 at 50%.
pub const EIGHT_ROUTINE: [(u32, u32); 8] = [
    (75, 60),
    (50, 60),
    (75, 120),
    (50, 60),
    (110, 60),
    (50, 120),
    (110, 60),
    (50, 240),
];
/// The recovery of the 8-minute test between its two efforts, as a steady block of (percent of FTP, seconds). It lasts 10 minutes and is never scored.
pub const EIGHT_RECOVERY: (u32, u32) = (50, 600);
/// How long each free effort of the 8-minute test lasts, in seconds.
pub const EIGHT_EFFORT_SECS: u32 = 480;

/// The id of the ramp test's workout. Built-ins are never saved, so this only has to be stable within the app.
const RAMP_TEST_ID: Uuid = Uuid::from_u128(0x6f1b_7c2e_0a4d_4e8b_9c3f_5d2a_1e7b_0019);
/// The id of the 20-minute test's workout, which is stable for the same reason as `RAMP_TEST_ID`.
const TWENTY_MINUTE_TEST_UUID: Uuid = Uuid::from_u128(0x6f1b_7c2e_0a4d_4e8b_9c3f_5d2a_1e7b_0020);
/// The id of the 8-minute test's workout, which is stable for the same reason as `RAMP_TEST_ID`.
const EIGHT_MINUTE_TEST_UUID: Uuid = Uuid::from_u128(0x6f1b_7c2e_0a4d_4e8b_9c3f_5d2a_1e7b_0021);

/// A workout that the app ships. Its id is a name that does not change, and its test, if any, decides how the ride is scored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltIn {
    /// The stable id of the built-in, such as `ramp-test`.
    pub id: &'static str,
    /// The name the library shows.
    pub name: &'static str,
    /// The workout that is ridden.
    pub workout: Workout,
    /// The FTP test the workout is ridden as, or None for a plain built-in.
    pub test: Option<FtpTest>,
}

impl BuiltIn {
    /// A plain, editable copy of this built-in under `name`, with a new id, the same blocks and no test.
    pub fn copy(&self, name: &str) -> Result<Workout, LimitError> {
        if matches!(
            self.test,
            Some(FtpTest::TwentyMinute | FtpTest::EightMinute)
        ) {
            return Err(LimitError::BuiltInTestCannotBeCopied);
        }
        let mut workout = Workout::new(name)?;
        for block in &self.workout.blocks {
            workout.add_block(block.clone())?;
        }
        Ok(workout)
    }
}

/// The built-in workouts, in the order the library shows them.
pub fn built_in_workouts() -> Vec<BuiltIn> {
    vec![ramp_test(), twenty_minute_test(), eight_minute_test()]
}

/// The 8-minute test: the warm-up and the routine, then the first effort, the recovery and the second effort.
fn eight_minute_test() -> BuiltIn {
    let mut workout = Workout::with_id(EIGHT_MINUTE_TEST_UUID, "8-minute test")
        .expect("the 8-minute test name is a valid workout name");
    let mut add = |block: Block| {
        workout
            .add_block(block)
            .expect("the 8-minute test fits in a workout")
    };
    for (percent, secs) in std::iter::once(EIGHT_WARM_UP).chain(EIGHT_ROUTINE) {
        add(Block::steady(percent, secs).expect("each warm-up and routine block is valid"));
    }
    add(Block::free_ride(EIGHT_EFFORT_SECS).expect("the effort is a valid block"));
    let (percent, secs) = EIGHT_RECOVERY;
    add(Block::steady(percent, secs).expect("the recovery is a valid block"));
    add(Block::free_ride(EIGHT_EFFORT_SECS).expect("the effort is a valid block"));
    BuiltIn {
        id: EIGHT_MINUTE_TEST_ID,
        name: "8-minute test",
        workout,
        test: Some(FtpTest::EightMinute),
    }
}

/// The 20-minute test: the warm-up, then one free effort.
fn twenty_minute_test() -> BuiltIn {
    let mut workout = Workout::with_id(TWENTY_MINUTE_TEST_UUID, "20-minute test")
        .expect("the 20-minute test name is a valid workout name");
    for (percent, secs) in TWENTY_WARM_UP {
        workout
            .add_block(Block::steady(percent, secs).expect("each warm-up block is valid"))
            .expect("the 20-minute test fits in a workout");
    }
    workout
        .add_block(Block::free_ride(TWENTY_EFFORT_SECS).expect("the effort is a valid block"))
        .expect("the 20-minute test fits in a workout");
    BuiltIn {
        id: TWENTY_MINUTE_TEST_ID,
        name: "20-minute test",
        workout,
        test: Some(FtpTest::TwentyMinute),
    }
}

/// The ramp test: the warm-up, then one block per step.
fn ramp_test() -> BuiltIn {
    let mut workout = Workout::with_id(RAMP_TEST_ID, "Ramp test")
        .expect("the ramp test name is a valid workout name");
    workout
        .add_block(
            Block::steady(RAMP_WARM_UP_PERCENT, RAMP_WARM_UP_SECS)
                .expect("the ramp test warm-up is a valid block"),
        )
        .expect("the ramp test fits in a workout");
    for percent in (RAMP_START_PERCENT..=RAMP_END_PERCENT).step_by(RAMP_STEP_PERCENT as usize) {
        workout
            .add_block(
                Block::steady(percent, RAMP_STEP_SECS)
                    .expect("each ramp test step is a valid block"),
            )
            .expect("the ramp test fits in a workout");
    }
    BuiltIn {
        id: "ramp-test",
        name: "Ramp test",
        workout,
        test: Some(FtpTest::Ramp),
    }
}
