# Flywheel

Flywheel is a GNOME app, written in Rust with GTK 4 and libadwaita, that composes FTP-relative bike workouts and rides them on a Bluetooth bike trainer. For now it opens an empty window.

## Building and running

On Fedora:

```sh
sudo dnf install cargo rust clippy rustfmt gtk4-devel libadwaita-devel dbus-daemon
cargo run
```

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`cargo test` runs each test binary through `dev/test-run.sh`, which gives it temporary XDG data, cache and config folders and a session bus that does not exist. Tests therefore never read or write your own data, settings or keyring. The UI tests then start their own session bus and a Broadway display (`gtk4-broadwayd`, from the gtk4 package), so they need no screen and never reach your desktop.

## App data

The desktop entry, the metainfo file and the icons live in `data/`. The scalable and symbolic SVG icons are under `data/icons/hicolor/`, and `data/flywheel.gresource.xml` lists them. `build.rs` compiles them into the binary as a GResource, so the icons load the same in debug and release builds and nothing needs installing first. Validate the desktop entry and the metainfo with `desktop-file-validate data/io.github.lcs_crr.Flywheel.desktop` and `appstreamcli validate --no-net data/io.github.lcs_crr.Flywheel.metainfo.xml`.

The application ID is `io.github.lcs_crr.Flywheel`. It is set once in `APP_ID` in `crates/flywheel/src/lib.rs`, and it also appears in the file names under `data/`, in the paths of `data/flywheel.gresource.xml` and inside those files. To change it, edit `APP_ID`, rename the files, replace the ID in their contents and in the GResource paths, and run `cargo test`: `crates/flywheel/tests/app_data.rs` fails until they all agree.

The metainfo homepage URL and developer name are placeholders, marked in the file, and they need real public values before any public release.
