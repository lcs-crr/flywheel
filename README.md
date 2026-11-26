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

## Building a Flatpak

This builds a Flatpak of Flywheel on your own machine. It is local-only: Flywheel is not on Flathub, the manifest `io.github.lcs_crr.Flywheel.yml` is not a Flathub submission, and the result is a bundle file that you install yourself.

Once per machine, make sure the Flathub remote exists, then install the Flatpak builder, the GNOME 50 platform and SDK, and the `rust-stable` SDK extension. GNOME 50 is built on Freedesktop 25.08, so the extension is its `25.08` branch.

```sh
flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install flathub org.flatpak.Builder org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08
```

Then, from the repo root, build the manifest, turn the result into a bundle, install the bundle for your user and run it:

```sh
flatpak run org.flatpak.Builder --force-clean --user --repo=repo build-dir io.github.lcs_crr.Flywheel.yml
flatpak build-bundle repo flywheel.flatpak io.github.lcs_crr.Flywheel
flatpak install --user flywheel.flatpak
flatpak run io.github.lcs_crr.Flywheel
```

The first command downloads every crate listed in `cargo-sources.json`, which is the build's only network use, and then compiles the app in release mode with `cargo` running offline inside the SDK. That took about 30 seconds on a 16-core machine. Together with the bundle step it leaves `.flatpak-builder/` (the download and build cache), `build-dir/`, `repo/` and `flywheel.flatpak` in the repo root, and git ignores all four. The install step asks you to confirm, and the app needs the GNOME 50 runtime from the setup step. Installing a newer bundle over an installed one replaces it.

### Regenerating `cargo-sources.json`

The Flatpak build runs `cargo` offline, so `cargo-sources.json` lists every crate in `Cargo.lock` with its URL and checksum, and flatpak-builder downloads them before the build starts. The file is generated, not hand-written. Regenerate it whenever `Cargo.lock` changes, and commit the two together, because the build fails offline as soon as a locked crate is missing from the list.

The generator is `cargo/flatpak-cargo-generator.py` from [flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools). It needs Python 3.9 or newer and the packages `aiohttp` (3.9.5 or newer, below 4), `PyYAML` (6.0.2 or newer, below 7) and `tomlkit` (0.13.3 or newer, below 1). The committed file was generated with upstream commit `41c20aa10819cdb2a4f3ca171758a96d1955c018`. This block fetches that commit and the packages into a temporary directory, away from the repo, and runs the generator from the repo root:

```sh
TOOLS=$(mktemp -d)
git clone https://github.com/flatpak/flatpak-builder-tools.git "$TOOLS/flatpak-builder-tools"
git -C "$TOOLS/flatpak-builder-tools" checkout 41c20aa10819cdb2a4f3ca171758a96d1955c018
python3 -m venv "$TOOLS/venv"
"$TOOLS/venv/bin/pip" install 'aiohttp>=3.9.5,<4' 'PyYAML>=6.0.2,<7' 'tomlkit>=0.13.3,<1'
"$TOOLS/venv/bin/python" -I "$TOOLS/flatpak-builder-tools/cargo/flatpak-cargo-generator.py" Cargo.lock -o cargo-sources.json
```

On an unchanged `Cargo.lock` the output is byte-identical to the committed file, so `git diff --exit-code cargo-sources.json` succeeds. That makes it a quick check that your setup works.
