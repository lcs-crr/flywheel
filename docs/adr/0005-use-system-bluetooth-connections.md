# Use system Bluetooth connections

GNOME Bluetooth Settings owns trainer discovery and the Bluetooth link. Flywheel uses the existing link for FTMS control and shows previously used trainers as disconnected when their link is down. This gives the rider one place to manage Bluetooth.

The hardware check in [issue #94](https://github.com/lcs-crr/flywheel/issues/94) verified that GNOME could establish a link to a KICKR CORE, that the link survived closing Settings, and that Flywheel could control the trainer during a workout. Initial setup on that system required the one-time BlueZ trust setting described in the [troubleshooting guide](../trainer-connection-troubleshooting.md).

## Consequences

- The trainer picker updates as system connections change, directs the rider to Bluetooth Settings when the list is empty, and links to the troubleshooting guide.
- Flywheel automatically selects the remembered trainer when its Bluetooth link becomes available. The rider expressly selects a new trainer before Flywheel first uses it.
- Between rides, **Stop using trainer** clears the current selection and leaves Bluetooth connected. Flywheel waits for an explicit pick during the rest of that launch and keeps the remembered trainer for next time. **Forget trainer** also removes it from the saved choices.
- If Bluetooth drops during a ride, Flywheel pauses and directs the rider to Bluetooth Settings. The rider can stop the ride at any time. Flywheel waits for the same trainer without a timeout and enables **Resume** after regaining FTMS control.
