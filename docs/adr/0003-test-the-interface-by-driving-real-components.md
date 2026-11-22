# Test the interface by driving real components under Broadway

Flywheel tests its interface by building the real relm4 components under a Broadway display and driving them through their widgets, asserting what the rider sees and can press. The trainer is a fake behind the `Trainer` trait, so a test can script connection drops, shortfalls in power and unsupported features. The logic that needs no widgets (workout model, ride clock, importers and exporters, FTP test analysis) lives in `flywheel-core` and is tested there without GTK. Real Bluetooth behaviour can only be checked by hand against a real trainer.

This follows the approach in the sibling project Skillet, which has found that the defects are in the wiring between widgets, components and commands rather than in extracted logic.

## Considered Options

- Test only pure logic and check the widgets by hand. It is cheaper, but most of the app's behaviour during a ride is widget and timer wiring.
- Record and replay rendered frames. GTK has no mature tool for it, and a frame says nothing about what a control does when pressed.
