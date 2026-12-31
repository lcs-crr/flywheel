# Support the full workflow on touch-only phones

Flywheel will adapt its existing desktop interface so a rider can set up a trainer, compose a workout, and complete a ride on a touch-only Linux phone. A rider should be able to manage workouts and settings on the same device they use on the bike. [Issue #116](https://github.com/lcs-crr/flywheel/issues/116)

## Consequences

- The usable app window must work down to 360 × 294 logical pixels. Content may scroll vertically. When the on-screen keyboard further reduces the space, the focused field must stay reachable and its edit must survive closing the keyboard. [GNOME adaptive layout guidance](https://developer.gnome.org/hig/guidelines/adaptive.html)
- Touch, keyboard, and mouse must provide access to the same actions, including workout import and export, power-zone editing, block reordering, and ride graph panning.
- Resizing or rotating reflows the current screen in place, preserving unsaved edits and letting an active ride continue. Flywheel remembers deliberately chosen sizes down to the new minimum and retains a saved larger size when a smaller display temporarily constrains the window.
- During a ride, live power, the current target or grade, time left in the current step when applicable, and Pause/Resume and Stop stay visible without scrolling. The graph, other readings, and tuning controls may scroll when space is tight.
- Ship the AppStream declaration for mobile, desktop, keyboard, mouse, and touch with the UI changes once automated checks cover the minimum size and live reflow, and a touch-only run on a Linux phone verifies the full workflow, including the on-screen keyboard, file picker, and an active ride with a trainer. [Flathub device support guidance](https://docs.flathub.org/docs/for-app-authors/metainfo-guidelines#device-support)
