# Export leaves out step names and notes, and says so

An export writes the file when the only things the format cannot hold are step names and step notes, and then tells the rider what it left out: the step names, the step notes, or both, each with its count. A name that the file gives back when it is reopened is not reported, such as `Step`, `Ramp`, `Free ride`, a repeat's `Work` and `Recovery`, and in ZWO a ramp named `Warm-up` or `Cool-down`. A workout that has nothing left out gets no notice.

An export still refuses what would change how the workout rides, and says what stops it: a power range or zone, a cadence target where the format has none, an open-ended step, a stepped ramp, a repeat that the format cannot hold, a free-ride block in MRC or ERG, a workout description in MRC or ERG, and a cadence of 0. A name or a note never decides whether the export goes ahead.

## Considered Options

- Refuse any workout that has a step name or notes the format cannot hold. Nothing is lost without the rider knowing, but the composer labels its steps as Warm-up, Active, Recovery and Cool-down, so almost every workout the rider builds could not be exported at all, and the rider could not see why a harmless label stopped it.
- Leave them out without a word. Every workout exports, but the rider finds out only after reopening the file, if ever, that the names and notes are gone.
- Leave them out and tell the rider. Every workout that rides the same exports, and the rider knows what the file does not carry.

## Consequences

- `export_workout` returns the text together with what was left out, the same shape as an import's notes. The app shows the notice in the toast after the file is written, and not when the write fails.
- A file reopened from an export matches the original in powers, durations, ramps, repeats and cadence targets. Only the names and notes differ, and the steps carry the names that the format gives back.
- A legacy block's purpose is the name its step gets when the block is converted, so it is left out and reported like a name instead of being refused.
- The rule for any other format or setting is the same: a loss that does not change how the workout rides is reported, and any other loss is refused.
