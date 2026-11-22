# Power targets are a percent of FTP, never absolute watts

Every target power in a workout is stored as a whole percent of the rider's FTP, and watts are worked out only when a ride needs them. A workout therefore rescales by itself when the rider's FTP changes, for example after an FTP test, and one workout serves any rider.

## Considered Options

- Store absolute watts, as ERG files do. A workout would then go stale as soon as FTP changes, and the rider would have to edit every block.
- Store both and let each block choose. This doubles the composer, the file format and the importers, and it breaks the promise that workouts follow FTP.

## Consequences

- Importing an ERG file converts its watts to whole percent at the FTP current at import time. The workout no longer remembers the original watts, and the import summary says so.
- Exporting to ERG converts percent to watts at the current FTP.
- FTP is never empty, because every target and every FTP test scales from it. First launch asks the rider for an estimate.
- Free-ride blocks have no target power, and so are the one block kind outside this rule.
