# Flywheel

Flywheel is a GNOME app, written in Rust with GTK 4 and libadwaita, that composes FTP-relative bike workouts and rides them on a Bluetooth bike trainer. For now it opens an empty window.

## Building and running

On Fedora:

```sh
sudo dnf install cargo rust clippy rustfmt gtk4-devel libadwaita-devel
cargo run
```

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`cargo test` runs each test binary through `dev/test-run.sh`, which gives it temporary XDG data, cache and config folders and a session bus that does not exist. Tests therefore never read or write your own data, settings or keyring. The main window test needs a display: where there is none, it says so and passes without checking the window.

The application ID is a placeholder, `io.github.OWNER.Flywheel`, until the project chooses its reverse-DNS ID.
