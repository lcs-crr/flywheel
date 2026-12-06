# Flywheel

A GNOME app for composing time-based cycling workouts out of simple blocks and riding them on a Bluetooth bike trainer, with every power target expressed relative to the rider's FTP.

## Language

**Rider**:
The single person Flywheel is used by; there are no multiple rider profiles.
_Avoid_: User, athlete, cyclist

**FTP**:
The rider's functional threshold power in watts, held as one global value. Every power target is relative to it.
_Avoid_: Threshold, power setting

**Trainer**:
The Bluetooth bike trainer the rider rides on and that Flywheel controls.
_Avoid_: Bike, device, turbo, rollers

**Remembered trainer**:
The rider’s last saved trainer choice. Flywheel selects it automatically when its Bluetooth connection becomes available.

**Previously used trainer**:
A trainer Flywheel has successfully controlled before. It remains in the picker as disconnected while its Bluetooth connection is unavailable.

**Target power**:
The power a trainer is asked to hold, always stated as a percentage of FTP and resolved to watts only when a ride needs it.
_Avoid_: Setpoint, intensity, watts target

**Power range**:
A lower and upper power target, expressed as percentages of FTP, for an effort. Its midpoint is the target power sent to the trainer in ERG mode.

**Power zone**:
A named power range that a step can target.
_Avoid_: Zone, training zone

**Standard zones**:
Six, seven or eight power zones offered ready-made in Preferences. Applying them replaces the current power zones, and the applied zones become ordinary power zones that the rider can edit.
_Avoid_: Preset, zone template, zone profile, zone set

**Cadence target**:
A desired pedalling cadence for an effort, shown alongside the rider's actual cadence.

**ERG mode**:
How Flywheel drives a trainer during any block that has a target power: the trainer holds that power regardless of the rider's cadence.
_Avoid_: Resistance mode, slope mode, simulation

## Workouts

**Workout**:
A named, time-ordered list of blocks, composed by the rider and saved for reuse.
_Avoid_: Session, plan, routine, program

**Library**:
The rider's saved workouts, listed together with the built-in workouts.
_Avoid_: Collection, catalogue, folder

**Built-in workout**:
A read-only workout that ships with Flywheel, such as an FTP test. Duplicating one gives an ordinary workout the rider can edit.
_Avoid_: Template, preset, starter workout

**Block**:
One building piece of a workout, with a planned duration.
_Avoid_: Step, segment, interval (for a block)

**Open-ended step**:
A workout step that continues until the rider advances it. Its planned duration contributes to the estimated workout length.

**Steady block**:
A block that holds one target power for its duration.
_Avoid_: Constant block, flat block

**Ramp block**:
A block that moves linearly from a start target power to an end target power over its duration.
_Avoid_: Progression

**Purpose**:
An optional label on a steady or ramp block, one of warm-up, active, recovery or cool-down, that names what the block is for without changing how it is ridden.

**Warm-up**:
The portion intended to prepare the rider for the workout, with a steady or gradually increasing target power.

**Active block**:
A block intended for the work portion of a workout.

**Recovery block**:
A low-power block intended for recovery between efforts.

**Cool-down**:
A block intended for low-power riding at the end of a workout.

**Stepped ramp**:
A block that moves from a start target power to an end target power in a set number of equal steps, each held at a steady level for the same time.

**Intervals block**:
A block that repeats a work part and a rest part a set number of times, each part with its own duration and target power.
_Avoid_: Set, interval training

**Repeat block**:
A block that runs a series of repeat steps in order and repeats the whole series a set number of times.
_Avoid_: Pattern block, cycle, loop, sequence

**Repeat step**:
One part of a repeat block, with its own duration and target power.
_Avoid_: Part

**Free-ride block**:
A block with a duration but no target power: the trainer leaves ERG mode and the rider chooses their own effort.
_Avoid_: Open block, free effort, no-target block

**Grade**:
The road slope, in whole percent, that the trainer simulates during a free-ride block. It starts at 0 and the rider nudges it up or down.
_Avoid_: Slope, incline

**Profile**:
A workout's blocks laid out as target power over time, with each free-ride block as a band that has no level. On the ride screen it shows the targets as the trainer was or will be sent them, at the intensity then in force.
_Avoid_: Graph, chart, plot

**Workout file**:
A workout kept outside Flywheel's own store in one of three shared formats: MRC, ERG or ZWO. Flywheel imports from and exports to them, and an import becomes a new workout in the library with notes on anything that was changed or left out. An export writes the file even when the format has no place for step names or notes, and tells the rider what it left out; it refuses only what would change how the workout rides.
_Avoid_: Course file, Zwift file

## Riding

**Ride**:
One execution of a workout on a trainer, stepping through its blocks in order.
_Avoid_: Session, activity, run, play

**Countdown**:
The short wait at the start of a ride before its first block begins.

**Pause**:
A hold on a ride: its clock and the trainer stop until the rider resumes, and time spent paused does not count towards the ride. Stopping ends the ride instead.
_Avoid_: Freeze

**Reconnect**:
The return of the same trainer after its Bluetooth connection dropped during a ride. Flywheel regains control once Bluetooth is restored, and the rider chooses when to resume.

**Intensity**:
A ride-wide percentage that scales every target power the trainer is sent. It starts at 100% and the rider nudges it up or down during a ride, except in an FTP test.
_Avoid_: Difficulty, scale, offset

**Now marker**:
The line on the profile that shows where the ride is.
_Avoid_: Playhead, cursor, position

**Viewport**:
The stretch of the profile that the ride screen shows at one time. It follows the now marker until the rider scrolls it away.
_Avoid_: Window, zoom, scroll area

**Power trace**:
The line of the rider's actual power over time, drawn on the profile for the part of the ride already ridden. It breaks at a pause and wherever the reading is missing, instead of joining across the gap.
_Avoid_: Power curve, power graph, history

**Power log**:
The raw power samples taken during one FTP test, kept so the test can be scored. It is never drawn: the rider sees the power trace. Bare "log" means this and nothing else.
_Avoid_: Power trace (the drawn line), power history, samples

**FTP test**:
A ride whose purpose is to estimate the rider's FTP and propose a new value. It is the ramp test: a warm-up, then one-minute steps that rise until the rider cannot keep up, scored from the best minute.
_Avoid_: Benchmark, assessment

**Shortfall**:
In an FTP test, the rider's power staying well below the target for long enough that the test ends early, because the result would no longer mean anything.
