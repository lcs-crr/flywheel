---
type: trainer integration
title: FTMS and BlueZ Integration
description: How Flywheel attaches to system-connected trainers through BlueZ, exchanges FTMS control and readings, and handles failures without exposing Bluetooth identity. Includes operational troubleshooting and hardware verification boundaries.
tags: [trainer, ftms, bluez, bluetooth, control-point, indoor-bike-data, diagnostics]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-07T20:34:47.949Z
sources:
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-532950c3dd45331a2dfc4c00
    resource: repo://crates/flywheel-trainer/src/bluez.rs
  - id: openwiki-source-ac6a874962c6abce10daf489
    resource: repo://crates/flywheel-trainer/src/ftms.rs
  - id: openwiki-source-4aaa1c8c46a0ce017d11f18a
    resource: repo://crates/flywheel-trainer/tests/fake_backend.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-9ed0c4ec074831dd0fd0372b
    resource: repo://dev/coverage.sh
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-af21b0ad95d49823eaa9fe49
    resource: repo://docs/adr/0005-use-system-bluetooth-connections.md
  - id: openwiki-source-5e41de67fb7e2c2add31f616
    resource: repo://docs/trainer-connection-troubleshooting.md
generated: { by: "openwiki/0.9.0", at: "2026-12-07T20:34:47.949Z" }
---

# FTMS and BlueZ Integration

Flywheel controls trainers through the standard Bluetooth **Fitness Machine Service (FTMS)**. It requests control, sets target power or simulation parameters and reads power and cadence. [ADR 0002](../../docs/adr/0002-trainer-control-through-ftms-only.md) rejects a proprietary, brand-specific protocol and a Cycling Power Service or ANT+ fallback that cannot set target power. A trainer without FTMS is unsupported; Flywheel checks its capabilities before a ride.

The [Trainer Abstraction](trainer-abstraction.md) separates `TrainerBackend` and `Trainer` from their implementations. `ftms.rs` is pure byte encoding and decoding, while `bluez.rs` exchanges those bytes with BlueZ via `bluer`. The application constructs a `BluezBackend`, but its D-Bus session opens lazily on first use. A missing or unpowered default adapter or failure to obtain it produces `BluetoothUnavailable`.

## System links and logical attachment

[ADR 0005](../../docs/adr/0005-use-system-bluetooth-connections.md) assigns discovery, pairing and the Bluetooth link to GNOME Bluetooth Settings. Flywheel does not start discovery or establish or terminate that system link. The rider connects the trainer in Settings, then picks it in Flywheel; a remembered trainer may be selected automatically when available.

`connected_trainers` reads a snapshot of the default adapter's known devices and includes only devices that are connected, have resolved services and expose the FTMS UUID. Their `TrainerId` is the address and their display name falls back to `Unnamed trainer`. A device whose handle can no longer be opened is skipped; failures reading connection, service resolution or UUIDs fail the snapshot rather than pretending the list is empty. Name lookup failure uses the fallback. Trainer status polls every 500 ms while the live list matters and every two seconds when idle. On a failed snapshot it retains the last list; a successful snapshot missing the active trainer can signal loss. Results predating attachment or a link loss are ignored.

```mermaid
sequenceDiagram
    actor Rider
    participant Settings as Bluetooth Settings
    participant Status as Trainer status
    participant Backend as BluezBackend
    participant Trainer as BluezTrainer
    participant Bike as Trainer over BlueZ
    Rider->>Settings: Connect trainer
    Settings->>Bike: Establish system Bluetooth link
    Status->>Backend: connected_trainers
    Backend->>Bike: Check connection and resolved FTMS services
    Backend-->>Status: Connected trainer snapshot
    Rider->>Status: Select trainer
    Status->>Backend: connect trainer ID
    Backend->>Bike: Verify existing link
    Backend->>Trainer: Open logical FTMS session
    Trainer->>Bike: Read features and subscribe to data and answers
    Backend->>Trainer: prepare and request control
    Trainer->>Bike: Write Control Point request
    Bike-->>Trainer: Indicate matching response
    Trainer-->>Status: Ready trainer
    Bike-->>Trainer: Indoor Bike Data notifications
    Trainer-->>Status: Broadcast readings
```

The sequence shows successful system connection, logical attachment and FTMS control; failure paths are described below.

`connect(id)` parses the address without logging its contents, obtains the device and requires it already to be connected. A bad ID or a link that is no longer connected yields `ConnectionFailed`. It opens a logical `BluezTrainer` and runs the shared `prepare` check. Opening or preparation failure never disconnects the system Bluetooth link.

Opening waits up to 10 seconds for service resolution, polling every 100 ms. Failed resolution reads are retried and logged at most once during that wait. It locates characteristics only within FTMS, reads and decodes the feature word, then subscribes to Indoor Bike Data and the Control Point before sending any request. Missing characteristics or a timeout fail attachment. Three owned tasks pump readings, pump control responses and watch the link; they are aborted on logical disconnect or drop.

`prepare` requires **power target setting** and **power measurement**, in that order. If either is missing, it disconnects the logical session and returns `FeatureNotSupported` for the first missing feature. It then requests control: `ControlNotPermitted` becomes `ControlHeldByAnotherApp`, and another failure becomes `ConnectionFailed`; both clean up the logical session. The fake backend uses the same preparation, so a successful attachment is ready for control in either implementation.

## FTMS identifiers and encoding

The Bluetooth SIG's assigned 16-bit numbers are widened onto the Bluetooth base UUID. A unit test pins the resulting UUIDs.

| Number | Meaning | Use |
| --- | --- | --- |
| `0x1826` | Fitness Machine Service | Identifies an eligible resolved service |
| `0x2ACC` | Fitness Machine Feature | Read during attachment |
| `0x2AD2` | Indoor Bike Data | Notifications to Flywheel |
| `0x2AD9` | Control Point | Requests and response indications |

### Feature word

`decode_features` reads two little-endian 32-bit words; fewer than eight bytes is `Malformed`. The machine word keeps average speed (bit 0), cadence (1), total distance (2), resistance level (7), heart rate (10) and power measurement (14). The target setting word keeps power target setting (3) and simulation parameters (13). Other bits are ignored.

### Control Point requests and answers

`encode_control_request` writes an opcode followed by little-endian parameters:

| Request | Bytes |
| --- | --- |
| Request Control | `00` |
| Reset | `01` |
| Set Target Power | `05`, then signed 16-bit watts, saturated at the signed maximum |
| Start or resume | `07` |
| Stop | `08 01` |
| Pause | `08 02` |
| Set Simulation Parameters | `11`, then signed 16-bit wind speed in thousandths of m/s and grade in hundredths of a percent, unsigned 8-bit rolling resistance in ten-thousandths and wind resistance coefficient in hundredths of kg/m |

Simulation values are scaled, rounded and clamped to the field range. Stop and Pause share an opcode. A response begins with `80`, the request opcode and a result code; optional trailing parameters are ignored. Codes `01`–`05` mean Success, Op Code Not Supported, Invalid Parameter, Operation Failed and Control Not Permitted. Short frames, non-responses and reserved codes are `Malformed`; `ResultCode::into_result` maps rejections to the corresponding `TrainerError`.

For each request, `send` first acquires a mutex, then checks that the logical state is Connected. It subscribes to the answer broadcast before writing and waits up to five seconds for the same request opcode. Other opcodes and lagged messages are skipped, a closed channel yields `ConnectionFailed`, and timeout yields `OperationFailed`. A matching result is converted to success or rejection. Target power and simulation requests are feature-gated before writing; request control, start, pause and stop are not.

### Indoor Bike Data

`decode_indoor_bike_data` reads a 16-bit flags word and fields in bit order, skipping unexposed fields by size. The resulting `Reading` has optional speed, cadence, signed power and heart rate:

- Bit 0 is inverted: speed is present when clear, in hundredths of km/h.
- Bit 2 set means cadence is present, in half-rpm units. The decoder follows the GATT definition and observed trainers rather than the opposite reading printed in FTMS v1.0 Table 4.10.
- Bit 6 supplies signed instantaneous power; bit 9 supplies one-byte heart rate.
- Average speed and cadence, distance, resistance, average power, energy, metabolic equivalent, elapsed time and remaining time are skipped.

A packet truncated inside a required field is `Malformed`. The reading task drops malformed packets. Readings and decoded answers use 64-message broadcast channels; subscribers receive messages from the point of subscription. Answers are logged using fixed request and result names, including `unknown` for an unrecognized code.

## Link loss and recovery

A logical trainer starts Connected. The link watcher changes it to **Dropped** only on an observed BlueZ `Connected(false)` event while it is still Connected. Failure to open the event stream or the stream ending does not itself prove a drop; the listing poll can detect a missing trainer. Logical `disconnect` publishes Disconnected and aborts the tasks, returning success without calling BlueZ disconnect. This avoids confusing a rider-requested stop with a link loss and leaves the system link intact.

During a ride, Flywheel pauses on loss and waits for the same system-connected trainer, retrying FTMS attachment; the rider can stop while waiting and resume after control is regained. See [Ride Screen](../app/ride-screen.md) and [ADR 0005](../../docs/adr/0005-use-system-bluetooth-connections.md). Between rides, **Stop using trainer** clears the selection for the launch but keeps the remembered choice and Bluetooth link; **Forget trainer** also removes the saved choice.

## Privacy and troubleshooting

A real `TrainerId` contains a Bluetooth address. `TrainerId` and `SystemTrainer` redact IDs and names in `Debug`. BlueZ failures are logged using fixed operation names and allow-listed, data-free error-kind labels; all other kinds are `other`, and raw BlueZ error text is never logged. Invalid-address parsing logs only a fixed label. Tests check plain, distinct labels, data-carrying kinds and an invalid-address example. See [Repository Conventions](../operations/repository-conventions.md).

For a missing trainer, wake it, close competing controllers, enable Bluetooth and connect it in **Settings → Bluetooth**. If connected but unavailable in Flywheel, check FTMS, firmware, power measurement and target power support; control permission is separate from a Bluetooth link. The [troubleshooting guide](../../docs/trainer-connection-troubleshooting.md) includes a narrowly scoped BlueZ trust workaround for an original KICKR CORE, instructions to undo it, and privacy-conscious reporting guidance. Use it only for a device you can identify and intend to trust.

## Testing and hardware verification

Pure FTMS unit tests cover byte layouts, flags, offsets, truncation and response codes. BlueZ unit tests cover UUIDs and safe diagnostic labels. [Fake backend tests](../../crates/flywheel-trainer/tests/fake_backend.rs) cover snapshots, attachment without scanning, required capabilities, control refusal, Bluetooth unavailability and a system link drop; they also verify failed preparation leaves the system link available. See [Test Strategy](../testing/test-strategy.md).

The BlueZ module states that real-system behavior requires human verification, and `dev/coverage.sh` lists it separately from the library coverage total. Hardware checks should exercise the system-managed connection, service resolution, subscriptions, control responses, readings and link loss rather than assume the fake verifies D-Bus behavior. ADR 0005 records a KICKR CORE workout with live readings and power changes after GNOME connected it; the troubleshooting guide documents the tested environment and one-time trust setting. This is evidence for that setup, not a guarantee for every adapter or trainer.
