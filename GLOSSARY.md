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

**Target power**:
The power a trainer is asked to hold, always stated as a percentage of FTP and resolved to watts only when a ride needs it.
_Avoid_: Setpoint, intensity, watts target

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
One building piece of a workout, with a fixed duration. There are exactly four kinds: steady, ramp, intervals and free-ride.
_Avoid_: Step, segment, interval (for a block)

**Steady block**:
A block that holds one target power for its duration.
_Avoid_: Constant block, flat block

**Ramp block**:
A block that moves linearly from a start target power to an end target power over its duration. A warm-up or cool-down is a ramp block, not a separate kind.
_Avoid_: Warm-up block, cool-down block, progression

**Intervals block**:
A block that repeats a work part and a rest part a set number of times, each part with its own duration and target power.
_Avoid_: Repeat, set, interval training

**Free-ride block**:
A block with a duration but no target power: the trainer leaves ERG mode and the rider chooses their own effort.
_Avoid_: Open block, free effort, no-target block

## Riding

**Ride**:
One execution of a workout on a trainer, stepping through its blocks in order.
_Avoid_: Session, activity, run, play

**FTP test**:
A ride whose purpose is to estimate the rider's FTP and propose a new value. It is one of three protocols: the ramp test, the 20-minute test or the 8-minute test.
_Avoid_: Benchmark, assessment

**Effort**:
The stretch of an FTP test's ride that is scored: for the 20-minute test, its one free-ride block after the warm-up; for the 8-minute test, its two free-ride blocks, the first after its warm-up and routine and the second after its recovery, of which the better average sets the score.
