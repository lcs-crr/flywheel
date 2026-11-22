# Trainers are controlled through FTMS only

Flywheel talks to a trainer only through the standard Bluetooth Fitness Machine Service (FTMS): it requests control, sets the target power, sets simulation parameters for free-ride blocks, and reads power and cadence from the trainer's notifications. Wahoo trainers also speak a proprietary protocol, but FTMS is documented, works across brands, and has been available on KICKR trainers through firmware updates since 2021.

## Considered Options

- Wahoo's proprietary protocol. It is undocumented, tied to one brand, and would need reverse-engineering and its own tests.
- A Cycling Power Service fallback or ANT+. Neither can set a target power, so they cannot drive a ride.

## Consequences

- A trainer without FTMS, such as one still on old firmware, is not supported.
- At connect, Flywheel reads the Fitness Machine Feature characteristic and tells the rider what the trainer lacks, instead of failing mid-ride.
- The FTMS client sits behind a `Trainer` trait, so a fake trainer can stand in for tests and for development without hardware.
