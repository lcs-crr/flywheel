# Files

- [FTMS Protocol and BlueZ Backend](ftms-bluez-backend.md) - How Flywheel encodes FTMS and uses BlueZ to discover, connect to, and control Bluetooth trainers, including failure handling and hardware verification.
- [Trainer Abstraction, Fake and Replay Backends](trainer-abstraction.md) - The flywheel-trainer public seam — the TrainerBackend scan and connect trait, the Trainer trait, advertised Features and the required-feature check, connection state, readings, simulation parameters and the error vocabulary — and the two backends that need no Bluetooth, the scriptable fake used by every UI test and the replay backend that plays a recorded ride so the interface can be previewed without a trainer.
