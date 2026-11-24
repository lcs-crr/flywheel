# App icon redesign

Date: 2026-11-24. Size: a small change.

## Intent

Replace the plain wheel logo with one that shows what Flywheel is for: an indoor bike trainer, drawn in the contemporary GNOME app icon style. The rider's style references were GNOME Circle-type icons (a clipboard, a quote book, a synth keyboard, a padlock, an ID badge): front-facing objects in bright palette colours with a darker front edge for depth. Their subject references were a side-on silhouette of a direct-drive trainer and two exercise-bike icons. From mockups in the visual companion the rider chose concept A, variant A1: a direct-drive trainer seen side on.

## Goals

- Full-colour icon `data/icons/hicolor/scalable/apps/io.github.lcs_crr.Flywheel.svg` showing A1: a blue trainer body leaning up to the right, a silver cassette at its top where the bike mounts, a white flywheel with a blue ring at its foot, a rear leg on a hinge ending in a foot pad, a small status light on the body and a highlight along its left edge.
- Symbolic icon `data/icons/hicolor/symbolic/apps/io.github.lcs_crr.Flywheel-symbolic.svg` showing the same trainer (body, flywheel, leg) as a one-colour 16 px glyph.
- Both read clearly on light and dark backgrounds: the full-colour icon at 128, 64 and 32 px, the symbolic at 16 px.

## Non-goals

- No change to file names, the application ID, the GResource bundle, the desktop file, the metainfo or any Rust code.
- No nightly or development icon variant.
- No PNG exports; Flathub accepts SVG.

## Anti-goals

- An icon that reads as a generic exercise bike, a hazard sign, a fan or a speaker (each came up in the mockups).
- Copying a real trainer brand's product shape or colours closely.

## Constraints

- GNOME HIG app icons: drawn on a 128 px canvas without filling it; no extreme aspect ratio; top-and-front perspective with a darker front profile at most 4 px tall; colours from the standard GNOME palette; flat fills on straight surfaces and gradients on curved ones; shadows avoided and never outside the silhouette; designed at 128 px, viewed at 64 px, scaled to 32 px; shapes on the 2 px grid.
- Flathub quality guidelines: square SVG; does not touch the canvas edges; no thin shapes; good contrast on light and dark backgrounds, with dark colours near the edges a known problem; no baked-in shadows or glows.
- GNOME symbolic icons: 16 × 16, one colour, `-symbolic` suffix (the existing name already has it).
- Public repository: nothing personal in the files.

## Approaches

- **Hand-written SVG (chosen, Claude's call).** Write the two final SVGs directly as plain shapes with short comments, like the current files. Matches the repo, gives a reviewable diff, and adds no tooling.
- Commit the Python script that drew the mockups. Rejected: it adds a Python tool to a Rust repo for a one-off asset.
- Draw in Inkscape on GNOME's icon template. A good fit for a human designer but not something Claude can drive here; the rider can still retouch the hand-written SVG in Inkscape later.

## Decided with the rider

- Subject: a direct-drive bike trainer, side on (concept A), in the polished variant A1.
- Colours as in A1: blue body, white flywheel with a blue ring, silver cassette.

## Claude's calls

Polish within A1, so the icon meets the guidelines above:

- Drop the soft shadow around the flywheel; separate it from the body with its darker front profile instead.
- Fill the body flat blue (a straight surface) and keep gradients for the round parts.
- Lighten the leg and foot from dark grey to mid grey so they hold up on dark backgrounds.
- Pull the drawing in to span roughly x 12 to 116, so nothing touches the canvas edges, with every part sitting on one baseline.
- Keep the leg at least 8 px thick and shapes on the 2 px grid where practical.

## Left to the builder

- Exact coordinates and sizes, and the number of cassette teeth.
- How far to simplify the symbolic glyph at 16 px, for example whether the cassette survives as a ring.

## Verification

- Both files parse as XML and render with librsvg.
- Render the full-colour icon at 128, 64 and 32 px and the symbolic at 16 and 32 px on light (`#fafafa`) and dark (`#242424`), and show them in the visual companion for the rider's sign-off.
