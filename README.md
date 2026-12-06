# Flywheel

Flywheel is a GNOME app, written in Rust with GTK 4 and libadwaita, that composes FTP-relative bike workouts and rides them on a Bluetooth bike trainer.

![Flywheel's workout library showing FTP tests and saved workouts](docs/screenshot.png)

## What it does

- Composes workouts from eight block choices, with targets and ranges relative to your FTP. Configure your own power zones or start from the standard 6-, 7- or 8-zone choice, add step names, notes and cadence targets, and make steps open-ended.
- Keeps a library of your workouts and the built-in ones. The ramp FTP test stays read-only; Duplicate saves an editable copy.
- Rides a workout on the trainer. The ride screen shows the workout's profile with a marker for now and your power drawn over the part you have ridden. You can pause, stop, skip a block, nudge the intensity by 5% steps, and set the grade in a free-ride block.
- Runs the ramp FTP test, scores it and proposes a new FTP.
- Imports and exports workouts as MRC, ERG and ZWO files, refusing a file or export when Flywheel cannot preserve its workout settings. The MRC and ERG layouts were not checked against the format documentation, so files from other software may differ in small details.
- Remembers the size of the main window between sessions.

Your settings are kept in a `flywheel` folder under your user config folder, and your workouts in a `flywheel` folder under your user data folder.

## Requirements

Flywheel drives the trainer through the standard Bluetooth Fitness Machine Service (FTMS) only, so it needs a trainer that supports FTMS, and BlueZ on Linux. See `docs/adr/0002-trainer-control-through-ftms-only.md`. It is not on Flathub yet: install a release bundle, as described under "Installing a release", or build the Flatpak yourself, as described under "Building a Flatpak".

Connect your trainer in **GNOME Settings → Bluetooth**, then select it from the trainer button in Flywheel. If you have trouble connecting, see [Troubleshoot trainer connections](docs/trainer-connection-troubleshooting.md).

## Layout

- `crates/flywheel-core`: the workout and ride model, the FTP test and the file formats, with no GTK.
- `crates/flywheel-trainer`: the FTMS client over BlueZ, and the fake and replay trainers.
- `crates/flywheel`: the GTK 4 and libadwaita app.

`GLOSSARY.md` defines the project's vocabulary, and `docs/adr/` records its design decisions.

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

`dev/coverage.sh` measures line coverage with cargo-tarpaulin (`cargo install cargo-tarpaulin`; it also needs `jq`, `gtk4-broadwayd` and `dbus-daemon`) and prints each library file's covered and total lines, then the library total and, apart from it, the total of the test files. Tarpaulin runs the test binaries itself, so the runner in `.cargo/config.toml` does not apply; the script gives them the same temporary folders and dead session bus, and `crates/flywheel-core/tests/isolation.rs` fails if it does not. The run rebuilds every test binary with full debug information and takes about eighteen minutes from a cold build. [`coverage-ratchet.txt`](coverage-ratchet.txt) holds the reference total for the library. CI does not measure coverage, because its test job already runs close to the runner's disk limit. Some library code can only be checked by hand, namely what talks to the real system, such as BlueZ, the idle inhibit and the file chooser dialogs ([ADR 0003](docs/adr/0003-test-the-interface-by-driving-real-components.md)). Two files are made up of nothing else, `bluez.rs` and `screen_keeper.rs`, so the summary lists them apart from the library total, which leaves them out, and still shows their size. System-bound code inside a file that also holds testable code stays in the total; the rest of what the report shows as uncovered is a gap that a test can close.

## Versioning

Every pull request raises the version, except those from Renovate and the OpenWiki update workflow, described below: a docs-only or CI-only change takes a PATCH bump like any other change. A push straight to `main` counts as a change too and bumps once. The version has the form `0.MINOR.PATCH`. Raise MINOR for a new feature, or for a change to what a user keeps, such as the workout file format or the settings file, and set PATCH back to 0. Raise PATCH for everything else, such as a bug fix, a documentation change, a test or a CI change. From `0.4.2`, a new feature gives `0.5.0` and a bug fix gives `0.4.3`.

Make one bump per pull request, before you commit, with one of these three forms from the repository root:

```sh
python3 dev/version.py bump patch
python3 dev/version.py bump minor
python3 dev/version.py bump 0.4.2
```

Each form changes the workspace version in `Cargo.toml`, the entries of the workspace crates in `Cargo.lock`, and the release version and date in the metainfo file together, then prints the change, such as `0.4.2 -> 0.4.3`. The date is today's unless you pass `--date YYYY-MM-DD`. The third form sets exactly the version you give, which must be three numbers with no leading zeros. If a place cannot be read or does not have the expected shape, the command prints one `error:` line and changes no file.

`python3 dev/version.py check` confirms that the workspace version, the workspace crates' entries in `Cargo.lock` and the metainfo release all agree, and prints the version when they do. Add `--base` with a git revision to also require that the version is higher than the one in that revision's `Cargo.toml`, for example `python3 dev/version.py check --base origin/main`. Versions compare part by part as numbers, so `0.10.0` is higher than `0.9.0`. The CI `version` job runs the same checks, and on a pull request it compares against the base branch, so it fails a pull request whose version is not higher than the base's or whose places disagree.

The script has its own tests, run with `python3 -m unittest discover -s dev`. They need Python 3.9 or newer and git, and they build their trees in a temporary directory, so they never touch your checkout.

Pull requests from Renovate and from the OpenWiki update workflow carry no bump. The CI `version` job recognises them by their author and branch (`renovate[bot]` on a `renovate/` branch, `github-actions[bot]` on `openwiki/update`) and skips only its comparison with `main`, so the check still reports success and the versions still have to agree in every place. When one is merged, the `release` job asks GitHub which pull request the pushed commit came in through and skips the release, instead of failing on the tag that the unchanged version already has. Any other push to `main` without a bump still fails it. Their changes ship in the next version someone raises, so a dependency update that reaches `main` on its own makes no release. A Renovate pull request that changes `Cargo.lock` still needs `cargo-sources.json` regenerated on its branch, as the [Regenerating `cargo-sources.json`](#regenerating-cargo-sourcesjson) section below describes, and that push carries no bump either.

## OpenWiki

The `openwiki/` folder is a generated evidence index of the repository for coding agents, and `AGENTS.md` says how they use it. `.github/workflows/openwiki-update.yml` refreshes it every Monday at 08:00 UTC and on a manual run (Actions, OpenWiki Update, Run workflow). It runs `openwiki code --update --print` with an OpenAI key and discards every change outside `openwiki/`. Then it opens a pull request from the branch `openwiki/update` with no version bump, which the CI `version` and `release` jobs allow for that branch, as the [Versioning](#versioning) section describes. The commit carries a `Co-Authored-By` trailer that names the model, so the generated content stays traceable from history.

A pull request opened with `GITHUB_TOKEN` starts no CI, so the workflow dispatches CI for that branch and waits for it to pass on the pull request's head commit. It then rebase-merges the pull request, the only merge method the repository allows. The merge makes no release, because it has no new version. It never commits `AGENTS.md`, `CLAUDE.md`, a workflow file or the Flatpak manifest, which stays human-written.

- **Nothing to document:** the run ends green and opens no pull request.
- **Failed or partial run:** the pull request keeps the pages finished before the failure, stays open and unmerged, and the job ends red. Rebase-merge it by hand to make that progress the baseline for the next run.
- **CI fails or cannot be reached:** the pull request stays open and unmerged and the job ends red.
- **`main` moved during the run:** the workflow refuses to merge and the job ends red, because a rebase merge would put the commit on top of a `main` that CI never tested. The next run starts from a fresh branch.

Under Settings, Secrets and variables, Actions, add the repository secret `OPENAI_API_KEY` and the repository variable `OPENWIKI_MODEL_ID` with the OpenAI model ID to use. Under Settings, Actions, General, enable "Allow GitHub Actions to create and approve pull requests". The first manual run on a repository with pending changes is the only end-to-end test of the merge, so watch it.

## Previewing a ride without a trainer

To see the ride screen without sitting on the bike, run the replay example. It starts the real app with a replay trainer in place of a Bluetooth one, so you connect through the trainer dialog as usual and pick "Replay trainer":

```sh
cargo run --example replay -- [--replay RECORDING.csv] [--speed FACTOR]
```

The trainer plays a recording once the ride starts, whatever power the ride asks of it. A pause holds the recording where it was, a stop rewinds it, and when it ends it starts again. Without `--replay` it plays `crates/flywheel/examples/replay/sample.csv`, ten synthetic minutes around a 200 W FTP that include a gap in the readings. `--speed` runs the ride and the recording faster than real time, up to 1000, and the default is 1.

A recording is a CSV file with the header `seconds,power_w,cadence_rpm,speed_kmh,heart_rate_bpm`, with one reading per row. An empty cell means the trainer sent no value for that field, a second with no row is a gap, and blank lines and lines that start with `#` are ignored. Keep recordings of your own rides outside the repository, because everything committed here is public.

The preview has its own application ID, `io.github.lcs_crr.Flywheel.Replay`, so it runs beside an installed Flywheel without handing its launch to that one. It also keeps its own settings and workouts in `flywheel-replay` folders under your user config and data folders, and it starts a new preview with an FTP of 200 W. Your own settings and workouts are never read or written. Delete those folders to start over.

The ride screen redraws every 100 ms of real time, so at a high speed its marker for the current time moves in jumps: at 30 times real time each redraw is about 3 seconds of the ride.

## App data

The desktop entry, the metainfo file and the icons live in `data/`. The scalable and symbolic SVG icons are under `data/icons/hicolor/`, and `data/flywheel.gresource.xml` lists them. `build.rs` compiles them into the binary as a GResource, so the icons load the same in debug and release builds and nothing needs installing first. Validate the desktop entry and the metainfo with `desktop-file-validate data/io.github.lcs_crr.Flywheel.desktop` and `appstreamcli validate --no-net data/io.github.lcs_crr.Flywheel.metainfo.xml`.

The application ID is `io.github.lcs_crr.Flywheel`. It is set once in `APP_ID` in `crates/flywheel/src/lib.rs`, and it also appears in the file names under `data/`, in the paths of `data/flywheel.gresource.xml` and inside those files. To change it, edit `APP_ID`, rename the files, replace the ID in their contents and in the GResource paths, and run `cargo test`: `crates/flywheel/tests/app_data.rs` fails until they all agree.

The metainfo's homepage, bug tracker and source-code URLs point at the GitHub project, and its developer name is the maintainer's public name.

## Installing a release

Every version that reaches `main` gets a git tag `v<version>` and a GitHub Release on the [Releases page](https://github.com/lcs-crr/flywheel/releases), with `flywheel.flatpak` attached. The bundle downloads without a GitHub login and stays there after the CI artifact expires, and GitHub generates the release notes from the pull request titles.

To install a release, download `flywheel.flatpak`, then run the commands below. The app needs the GNOME 50 runtime from Flathub, so the first command makes sure that remote exists. Installing a newer bundle over an installed one replaces it.

```sh
flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flywheel.flatpak
flatpak run io.github.lcs_crr.Flywheel
```

CI's `release` job runs after the checks, the `cargo-sources` check and the Flatpak build pass on a push to `main`. It tags the pushed commit, attaches the bundle that the same run's Flatpak build produced, and does nothing when the run is repeated on the same commit. If the version's tag already exists on a different commit, the job fails and names both commits, which means a change landed without raising the version.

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

CI builds the manifest on every push to `main` and every pull request, in a Flathub image with nothing cached, so each run compiles every crate from scratch with the build sandbox offline. Each run also bundles the result and keeps it as the `flywheel-flatpak` workflow artifact, a zip with `flywheel.flatpak` inside, which expires after the repository's artifact retention period (90 days by default). Download it from the run's page, unzip it, and install it with `flatpak install --user flywheel.flatpak` as above. A push to `main` that brings a new version also publishes the bundle as a GitHub Release, as described under "Installing a release".

### Regenerating `cargo-sources.json`

The Flatpak build runs `cargo` offline, so `cargo-sources.json` lists every crate in `Cargo.lock` with its URL and checksum, and flatpak-builder downloads them before the build starts. The file is generated, not hand-written. Regenerate it whenever `Cargo.lock` changes, and commit the two together, because the build fails offline as soon as a locked crate is missing from the list.

Renovate, configured in `renovate.json`, opens pull requests that update crates, and any of them that changes `Cargo.lock` needs the list regenerated on its branch, with the steps below, before it can merge: Renovate does not regenerate it. Renovate stops updating a branch once someone pushes to it, so after you push the regenerated list the pull request merges as pushed.

The generator is `cargo/flatpak-cargo-generator.py` from [flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools). It needs Python 3.9 or newer and the packages `aiohttp` (3.9.5 or newer, below 4), `PyYAML` (6.0.2 or newer, below 7) and `tomlkit` (0.13.3 or newer, below 1). The committed file was generated with upstream commit `41c20aa10819cdb2a4f3ca171758a96d1955c018`. This block fetches that commit and the packages into a temporary directory, away from the repo, and runs the generator from the repo root:

```sh
TOOLS=$(mktemp -d)
git clone https://github.com/flatpak/flatpak-builder-tools.git "$TOOLS/flatpak-builder-tools"
git -C "$TOOLS/flatpak-builder-tools" checkout 41c20aa10819cdb2a4f3ca171758a96d1955c018
python3 -m venv "$TOOLS/venv"
"$TOOLS/venv/bin/pip" install 'aiohttp>=3.9.5,<4' 'PyYAML>=6.0.2,<7' 'tomlkit>=0.13.3,<1'
"$TOOLS/venv/bin/python" -I "$TOOLS/flatpak-builder-tools/cargo/flatpak-cargo-generator.py" Cargo.lock -o cargo-sources.json
```

On an unchanged `Cargo.lock` the output is byte-identical to the committed file, so `git diff --exit-code cargo-sources.json` succeeds. That makes it a quick check that your setup works. A CI job in `.github/workflows/ci.yml` runs the same commands and fails when the regenerated file differs from the committed one, whether a crate is missing from the list or left in it after `Cargo.lock` dropped it. If you change the generator's commit or package ranges here, change them in that job too.

## Diagnostics

Flywheel prints diagnostics about the trainer and the settings file, for example a trainer that could not be reached, a connection that dropped, a command the trainer refused, or a settings file it could not use. Each is one line on stderr that starts with `flywheel: `. They are always on, there is no verbose switch, and Flywheel writes no file of its own. What it prints to stderr is kept by whatever launched it. For a Flatpak launched from the desktop, such as from the GNOME app grid, that is the user journal, and this finds the lines:

```sh
journalctl --user -g '^flywheel: '
```

Add `--since "1 hour ago"` to see only recent lines, or `-b` for the current boot. Started from a terminal, whether with `cargo run` or `flatpak run`, the lines appear in that terminal and not in the journal. The journal only keeps them across a reboot if your system stores it on disk, which means `/var/log/journal` exists.

The lines never contain a Bluetooth address, a serial number, the name you gave your trainer or a path in your home folder. Power and target values do appear. The journal's own output does add the date and your computer's hostname in front of each line, and `-o cat` leaves those off and prints just the messages, which is the form to paste into a bug report.

This was checked with a Flatpak launched from the GNOME app grid. On another desktop the journal may label the app's entries differently, which is why the command searches for the `flywheel: ` prefix and not for a name.
