---
type: trainer
title: FTMS Protocol and BlueZ Backend
description: How Flywheel speaks to a real bike trainer — the pure FTMS encoders and decoders (feature word, control point requests and answers, indoor bike data), the BlueZ backend that scans for FTMS trainers, connects, subscribes and matches each control request to its answer, the checks that follow every connection, how link drops and Bluetooth errors are reported without leaking identity, and why this code is verified by hand.
tags: [trainer, ftms, bluez, bluer, bluetooth, control-point, indoor-bike-data, adr-0002, diagnostics]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-44d77985ad29194abad2384a
    resource: repo://.coderabbit.yaml
  - id: openwiki-source-63b50a6123f4373d1a5f7a9b
    resource: repo://crates/flywheel-trainer/src/backend.rs
  - id: openwiki-source-532950c3dd45331a2dfc4c00
    resource: repo://crates/flywheel-trainer/src/bluez.rs
  - id: openwiki-source-ac6a874962c6abce10daf489
    resource: repo://crates/flywheel-trainer/src/ftms.rs
  - id: openwiki-source-9ed0c4ec074831dd0fd0372b
    resource: repo://dev/coverage.sh
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# FTMS Protocol and BlueZ Backend

Flywheel controls a trainer through one standard only: the Bluetooth **Fitness Machine Service (FTMS)**, version 1.0. ADR 0002 records the decision. Flywheel requests control, sets a target power, sets simulation parameters for free-ride blocks, and reads power and cadence from the trainer's notifications. A brand's proprietary protocol was rejected because it is undocumented and tied to one brand, and a Cycling Power Service or ANT+ fallback was rejected because neither can set a target power, so neither can drive a ride. The consequence is that a trainer without FTMS, such as one still on old firmware, is not supported, and that at connect Flywheel reads the Fitness Machine Feature characteristic and tells the rider what the trainer lacks instead of failing mid-ride.

<!-- openwiki: broken internal link [/openwiki/trainer/trainer-abstraction.md] link "/openwiki/trainer/trainer-abstraction.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The code is two layers in the `flywheel-trainer` crate, behind the `Trainer` and `TrainerBackend` traits described in [Trainer Abstraction](/openwiki/trainer/trainer-abstraction.md):

- `ftms.rs` is **pure**: functions between bytes and values, with no Bluetooth, so the byte layouts are pinned by unit tests against the specification.
- `bluez.rs` is the **BlueZ client**: it scans, connects and exchanges those bytes through `bluer`, the Rust client for the BlueZ daemon (the `bluetoothd` feature, with libdbus built from source so no system `dbus-1.pc` is needed).

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
[Workspace Architecture](/openwiki/architecture/workspace-overview.md) shows where the crate sits, and [Test Strategy](/openwiki/testing/test-strategy.md) explains how the rest of the app is tested without it.

## The four identifiers

The service and its three characteristics are the Bluetooth SIG's assigned 16-bit numbers, widened to full UUIDs on the Bluetooth base UUID.

| Number | What it is | Direction |
| --- | --- | --- |
| `0x1826` | the Fitness Machine Service, which a trainer advertises and which is the scan filter | advertised |
| `0x2ACC` | Fitness Machine Feature | read once at connect |
| `0x2AD2` | Indoor Bike Data | notifications to Flywheel |
| `0x2AD9` | Control Point | requests written by Flywheel, answers indicated back |

A unit test pins each widened UUID to its published text form.

## Decoding what the trainer is: the feature word

`decode_features` reads the 8 bytes of the Fitness Machine Feature characteristic as two little-endian 32-bit words, the machine word and the target setting word, with bit numbers from FTMS v1.0 Tables 4.3 and 4.4. A shorter value is `Malformed`, carrying the characteristic's name and the length it got. Only eight capabilities are kept:

| Word | Bit | Capability |
| --- | --- | --- |
| machine | 0 | average speed |
| machine | 1 | cadence |
| machine | 2 | total distance |
| machine | 7 | resistance level |
| machine | 10 | heart rate |
| machine | 14 | power measurement |
| target setting | 3 | power target setting (ERG) |
| target setting | 13 | simulation parameters |

Every other bit is ignored. Two of these are required to ride, as described under [the checks after connecting](#the-checks-after-connecting).

## Writing to the trainer: control point requests

`encode_control_request` turns a `ControlRequest` into an opcode followed by little-endian parameters.

| Request | Bytes |
| --- | --- |
| Request Control | `00` |
| Reset | `01` |
| Set Target Power | `05` then watts as a signed 16-bit value; watts above the signed 16-bit maximum saturate to it |
| Start (also used for resume) | `07` |
| Stop | `08 01` |
| Pause | `08 02` |
| Set Simulation Parameters | `11` then wind speed (signed 16-bit, thousandths of m/s), grade (signed 16-bit, hundredths of a percent), rolling resistance (unsigned 8-bit, ten-thousandths) and wind resistance coefficient (unsigned 8-bit, hundredths of kg/m) |

Simulation values are scaled, rounded to the nearest unit and clamped to the range of their field, so an out-of-range grade cannot wrap around. Stop and Pause share the opcode `08` and differ only in the control information byte.

## Reading the answer: control point responses

A response is an indication that begins with the response opcode `80`, then the opcode of the request it answers, then a result code, then optional parameters that are ignored. `decode_control_response` accepts result codes `01` to `05` and maps them to Success, Op Code Not Supported, Invalid Parameter, Operation Failed and Control Not Permitted. A frame that is too short, is not a response, or carries a reserved code is `Malformed`. `ResultCode::into_result` turns each rejection into the matching `TrainerError` variant, so a caller sees the same errors from the real and the fake trainer.

Two helpers name opcodes and codes in fixed words for diagnostics (for example "set target power" and "control not permitted"). Stop and Pause share one name because an answer does not say which of the two was sent, and a code the decoder would reject is named "unknown".

## Reading the ride: indoor bike data

`decode_indoor_bike_data` reads a 16-bit flags word and then the optional fields in bit order, skipping by size the ones Flywheel does not expose. It produces a `Reading` with speed, cadence, power and heart rate, each `None` when the trainer did not send it.

- **Bit 0 is inverted:** instantaneous speed (hundredths of km/h) is present when the bit is clear.
- **Bit 2 means cadence is present when set** (half-rpm units). The code notes that FTMS v1.0 Table 4.10 prints this bit the other way round, but the GATT definition of Indoor Bike Data says set means present and real trainers send it that way, so the decoder follows the GATT definition.
- **Bit 6 is instantaneous power**, read as a signed 16-bit value because the specification allows negative power.
- **Bit 9 is heart rate** (one byte).
- Average speed, average cadence, total distance, resistance level, average power, energy, metabolic equivalent, elapsed time and remaining time are skipped by their sizes.

A packet that ends inside a field it should contain is `Malformed`, naming Indoor Bike Data and the packet's length. The unit tests in `ftms.rs` pin the offsets of power, resistance and heart rate, that every optional field is skipped correctly, that a negative power reads as negative, and that short or reserved frames are rejected.

## The BlueZ backend

`BluezBackend` holds a lazily opened `bluer` session, so constructing it touches nothing on D-Bus. Every operation first takes the default adapter, and a failure to open the session, find the adapter or read its power state, or an adapter that is switched off, is reported to the rider as `BluetoothUnavailable`.

### Scanning

`scan` sets a discovery filter for the FTMS service on the low-energy transport, starts discovery and spawns a task that reports each device. The task reads each added device's advertised service list, passes on only those that advertise FTMS, takes the device's name (or "Unnamed trainer" when it has none) and sends a `DiscoveredTrainer` whose ID is the device address. The returned `Scan` aborts the task when it is dropped, which drops the discovery stream and ends the scan, and the task also ends if nobody is listening.

### Connecting

`connect(id)` parses the ID back into an address (a bad one is a `ConnectionFailed` logged only as "invalid address", because the parse error would carry the address text), gets the device, connects it if it is not already connected, and opens the FTMS session. If opening fails, the device is disconnected again before the error is returned. A connected `BluezTrainer` is then passed through `prepare`, the check shared with the fake backend.

Opening a session (`BluezTrainer::open`) goes in this order:

1. Wait for BlueZ to resolve the trainer's services, polling every 100 ms for up to 10 seconds, after which the connection has failed.
2. Find the characteristics, looking only inside the FTMS service, and read and decode the feature word. A missing characteristic is a failed connection.
3. Subscribe to Indoor Bike Data and to the Control Point **before** any request is sent, so no answer can be missed.
4. Start three tasks owned by the trainer: one decodes indoor bike data into a broadcast of `Reading`s (a packet that does not decode is dropped), one decodes control point answers into a broadcast of responses (and logs each), and one watches the link. All three are aborted when the trainer is dropped.

### The checks after connecting

`prepare` in `backend.rs` runs after the link is up on both the BlueZ and the fake backend. A trainer must advertise **power target setting and power measurement**; if either is missing it is disconnected and the connection fails with `FeatureNotSupported` naming the first one missing, which is what lets the app say what the trainer lacks. Then it requests control. A refusal with Control Not Permitted becomes `ControlHeldByAnotherApp`, any other failure becomes `ConnectionFailed`, and in both cases the trainer is disconnected so it is not left half-connected. A trainer that comes back from `connect` is ready to ride.

### Sending one request at a time

`send` is the control point handshake, used by `request_control`, `start`, `pause`, `stop`, `set_target_power` and `set_simulation_params`:

1. It fails with `NotConnected` unless the link state is Connected.
2. It takes a lock that holds **one request at a time**, so each answer can be matched to the request that caused it.
3. It encodes the request, remembers its opcode, and subscribes to the answer broadcast before writing, so the answer cannot arrive unseen.
4. It writes the bytes to the Control Point, then waits up to 5 seconds for an answer carrying the same request opcode. Answers for other opcodes and missed (lagged) messages are skipped, and a closed channel is a failed connection.
5. A timeout is `OperationFailed`. An answer is turned into success or the matching rejection with `ResultCode::into_result`.

Two requests are gated on the advertised features, so an unsupported one fails with `FeatureNotSupported` before any byte is written: Set Target Power needs power target setting, and Set Simulation Parameters needs simulation parameters. Request Control, Start, Pause and Stop are not gated.

### Link state and disconnecting

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The trainer publishes its `ConnectionState`: it starts Connected, and a link task turns it to **Dropped** when BlueZ reports the device's Connected property going false, but only if it was Connected. A disconnect the rider asked for publishes Disconnected first, so it is never mistaken for a drop. `disconnect` always returns success: BlueZ refuses to disconnect a device that is already gone, which leaves the same state, so the refusal is logged at Info rather than as a warning. Readings and answers are broadcast channels of 64 messages, and a subscriber sees only what arrives after it subscribes ([Ride Screen](/openwiki/app/ride-screen.md) shows how the ride consumes them, and how a drop is handled).

## Keeping Bluetooth identity out of the logs

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The repository is public and a trainer's ID is its Bluetooth address, so the BlueZ code never logs a `bluer` error's text. Each failure is logged as `<operation> failed: <label>` where both parts are fixed words. The label comes from an allow-list of the data-free `bluer` error kinds, each mapped to a lowercase phrase of letters and spaces with no digits, and every kind not on the list, including each kind that carries data such as an address or a name, is called "other". Tests check that each label is distinct and plain, that every data-free kind has its own, that the data-carrying kinds get the catch-all, and that an invalid-address error from the IANA documentation address range shares no octet with its label. `TrainerId` and `DiscoveredTrainer` print no address or name in `Debug` output either, and control point answers are logged by request and result names only ([Repository Conventions](/openwiki/operations/repository-conventions.md) states the public-repository rule behind this).

## Why this code is verified by hand

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The module's own note says the repository has no trainer to run it against: the code compiles and its pure parts are tested, and what a real adapter and trainer do is left to a human check. What the suite does cover is the byte layout in `ftms.rs`, the identifiers and label rules in `bluez.rs`, and everything above the `Trainer` trait through the fake backend, which shares `prepare` with this one ([Test Strategy](/openwiki/testing/test-strategy.md)). What only a real trainer can show is the part that talks to BlueZ: discovery filtering, connecting and service resolution, finding the characteristics, subscribing to notifications and indications, the answers a trainer really sends, and the link dropping.

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The same stance appears in three places: ADR 0003 has the BlueZ client checked by hand, `dev/coverage.sh` lists `bluez.rs` apart from the library coverage total, and the CodeRabbit review brief for this crate asks reviewers to say what to test by hand on a real trainer and to watch for unchecked lengths, flags and endianness in notifications, control point requests sent before control is granted or without waiting for the response, reconnects that leave stale state, and tasks not cancelled when the ride ends ([Repository Conventions](/openwiki/operations/repository-conventions.md)). The Flatpak build grants the app talk access to the system bus name of BlueZ ([CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md)).
