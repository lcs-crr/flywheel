# Troubleshoot trainer connections

Use **GNOME Settings → Bluetooth** to connect your trainer, then select it in Flywheel. If your trainer is greyed out in Flywheel, reconnect it in Bluetooth Settings and return to the trainer picker. It becomes selectable when its Bluetooth connection is active.

## Your trainer is missing or disconnected

1. Plug in the trainer and wake it according to the manufacturer's instructions. For a Wahoo KICKR CORE, turn the pedals a few times. Close any other training apps controlling it, including apps on a phone or tablet, and disconnect a bike computer if it is controlling the trainer. [Wahoo connection troubleshooting](https://support.wahoofitness.com/hc/en-us/articles/4408685335826-Cannot-connect-CORE-to-app-or-device) · [KICKR CORE firmware notes](https://support.wahoofitness.com/hc/en-us/articles/360000217839-KICKR-CORE-Firmware-Release-Notes)
2. Open **Settings → Bluetooth**, turn Bluetooth on, and select the trainer when it appears. Follow any pairing prompt. If the device details show a **Connection** switch, turn it on. Wait for **Connected** before returning to Flywheel. [GNOME Bluetooth setup](https://help.gnome.org/gnome-help/bluetooth-connect-device.html)
3. If Settings still cannot find the trainer, keep it near the computer and check the manufacturer's discovery instructions. If Bluetooth itself is unavailable, check that your adapter is present and enabled. For a KICKR CORE that remains unresponsive, Wahoo recommends unplugging it for 30–35 seconds, plugging it back in, and trying again. [GNOME Bluetooth troubleshooting](https://help.gnome.org/gnome-help/bluetooth-problem-connecting.html) · [Wahoo connection troubleshooting](https://support.wahoofitness.com/hc/en-us/articles/4408685335826-Cannot-connect-CORE-to-app-or-device)
4. If Settings returns to **Not Set Up**, quit Flywheel and repeat step 2 with the trainer awake and other controllers closed. If the same thing happens with an original KICKR CORE, see the [advanced workaround](#kickr-core-stays-at-not-set-up). For other models, use the manufacturer's setup and firmware instructions and report the exact failure if it persists. Wahoo documents a separate secure setup flow for equipped KICKR CORE 2 units. [Wahoo secure pairing instructions](https://support.wahoofitness.com/hc/en-us/articles/38241783421714-Securely-pair-a-KICKR-KICKR-BIKE-or-CORE-2-to-the-Wahoo-app)

## GNOME shows Connected but Flywheel cannot use the trainer

- **Missing from the picker or missing a required feature.** Check that the exact model and firmware support Bluetooth Fitness Machine Service (FTMS), power measurement, and target power control. The original KICKR CORE gained FTMS in firmware 1.1.1. Use the manufacturer's instructions to update firmware and close the manufacturer's app before retrying. [Flywheel trainer requirements](adr/0002-trainer-control-through-ftms-only.md) · [Flywheel capability check](../crates/flywheel-trainer/src/backend.rs#L59-L67) · [KICKR CORE firmware notes](https://support.wahoofitness.com/hc/en-us/articles/360000217839-KICKR-CORE-Firmware-Release-Notes)
- **Another app is already controlling this trainer.** Close the other app or disconnect the bike computer controlling it, then select the trainer again in Flywheel. A Bluetooth link and permission to control resistance are separate. [Flywheel trainer messages](../crates/flywheel/src/trainer_dialog.rs#L10-L17) · [Wahoo connection troubleshooting](https://support.wahoofitness.com/hc/en-us/articles/4408685335826-Cannot-connect-CORE-to-app-or-device)
- **Connection drops during a ride.** Reconnect the same trainer in **Settings → Bluetooth**. Return to Flywheel and press **Resume** after it regains control. Use **Stop** to end the ride while waiting. [Flywheel ride recovery](https://github.com/lcs-crr/flywheel/issues/96)

## KICKR CORE stays at Not Set Up

The following workaround was verified with an original Wahoo KICKR CORE on Fedora Workstation 45 with GNOME Settings 51.2.1, gnome-bluetooth 47.2, and BlueZ 5.88. It changes the persistent BlueZ trust setting for this trainer. Use it only for a trainer you can identify and intend to trust. [Hardware test and exact setting changed](https://github.com/lcs-crr/flywheel/issues/94#hardware-test-result) · [BlueZ settings storage](https://github.com/bluez/bluez/blob/5.88/doc/settings-storage.txt)

1. Quit Flywheel. Open **Settings → Bluetooth** and wake the trainer so it appears in the device list.
2. In a terminal, run `bluetoothctl devices`. Find your trainer in the output and substitute its own address for `TRAINER_ADDRESS` below. If you cannot identify a unique match, leave the trust setting alone and use the reporting steps below.
3. Run `bluetoothctl info TRAINER_ADDRESS` and check for **Trusted: no**. Run `bluetoothctl trust TRAINER_ADDRESS` to change it for that device.
4. Back in **Settings → Bluetooth**, select the trainer and turn on **Connection**. Once Settings shows **Connected**, close Settings, open Flywheel, and select the trainer. Turn the pedals to check live power.
5. If the workaround fails or you want to undo the trust change, run `bluetoothctl untrust TRAINER_ADDRESS`. [BlueZ command reference](https://github.com/bluez/bluez/blob/5.88/doc/bluetoothctl.rst)

On the tested KICKR CORE, the link stayed up after Settings closed and Flywheel completed a workout with live readings and changes in target power. GNOME shows its connection control once a device is paired or trusted. The exact error in initial setup is still unknown. FTMS specifies encryption for the Control Point, so a trainer that displays live readings can still fail to take resistance commands. Use model-specific setup instructions when the manufacturer requires secure pairing. [GNOME device activation code](https://github.com/GNOME/gnome-bluetooth/blob/47.2/lib/bluetooth-settings-widget.c#L1311-L1338) · [FTMS 1.0.1 specification, Table 4.1](https://www.fitmonster.club/SDK/FTMS_v101.pdf#page=16) · [Verified workout](https://github.com/lcs-crr/flywheel/issues/94#workout-result)

## Report a connection problem

Include your Flywheel version and install method, Linux distribution, GNOME and BlueZ versions, exact trainer model and firmware, and the message shown by GNOME or Flywheel. Say whether GNOME could see the trainer, whether **Connected** stayed on after Settings closed, and whether Flywheel showed live power. Avoid sharing Bluetooth addresses, serial numbers, or hostnames. [Report an issue](https://github.com/lcs-crr/flywheel/issues/new)

If you opened Flywheel from the GNOME app grid, reproduce the problem and collect recent Flywheel diagnostics with the command below. If you launched Flywheel from a terminal, copy its relevant output there. Review it before sharing because it can contain power and target values. [Flywheel diagnostics](../README.md#diagnostics)

```sh
journalctl --user --since '10 minutes ago' -o cat -g '^flywheel: '
```
