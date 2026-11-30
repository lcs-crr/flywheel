---
type: operations
title: CI, Versioning, Release and Flatpak Packaging
description: The five CI jobs (checks, version, cargo-sources, flatpak, release), how dev/version.py keeps one version in three files and what the version job enforces, how dev/release_plan.py decides whether a push to main makes a tag and GitHub Release carrying the Flatpak bundle, how the Flatpak manifest, cargo-sources.json, metainfo and desktop file fit together, and how Renovate is configured.
tags: [ci, github-actions, versioning, release, flatpak, cargo-sources, renovate, metainfo]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-13bbb2f8440674f4794be2f7
    resource: repo://cargo-sources.json
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-a7a69318633c6719f87112d9
    resource: repo://data/flywheel.gresource.xml
  - id: openwiki-source-f06017c06dc42905e8fde4ce
    resource: repo://data/io.github.lcs_crr.Flywheel.desktop
  - id: openwiki-source-933b949acb09ac05c0d0743a
    resource: repo://data/io.github.lcs_crr.Flywheel.metainfo.xml
  - id: openwiki-source-911932f5dc63d5ea4b710949
    resource: repo://dev/release_plan.py
  - id: openwiki-source-f0d48fe038202eb11e43a150
    resource: repo://dev/test_release_plan.py
  - id: openwiki-source-9d9aec1c7caaa90441586a23
    resource: repo://dev/test_version.py
  - id: openwiki-source-6a82f748b8a00d63e16e5f69
    resource: repo://dev/version.py
  - id: openwiki-source-b70c0ffdcda3fef5efba4d82
    resource: repo://io.github.lcs_crr.Flywheel.yml
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-cc2828785988d51226a4241e
    resource: repo://renovate.json
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---

# CI, Versioning, Release and Flatpak Packaging

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Everything that builds, checks, versions and ships Flywheel lives at the repository root and in `dev/`: one workflow (`.github/workflows/ci.yml`), two small Python scripts with their own tests, the Flatpak manifest with its generated crate list, the AppStream and desktop data under `data/`, and `renovate.json`. The conventions a contributor follows before pushing (when to bump, what to commit) are in [Repository Conventions](/openwiki/operations/repository-conventions.md), and what the test commands actually run is in [Test Strategy](/openwiki/testing/test-strategy.md).

## The CI workflow

`ci.yml` runs on a push to `main`, on every pull request, and on demand (`workflow_dispatch`). Pushes are limited to `main` so a pull request's branch is not tested twice. The token is read-only for the whole workflow, and only the `release` job asks for write access. Every third-party action is pinned to a full commit SHA with its version in a comment.

| Job | What it does | Gate |
| --- | --- | --- |
| `checks` | Installs GTK 4 and libadwaita development packages, `gtk4-broadwayd` (the display the UI tests draw on) and `dbus-daemon` from apt, then runs `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --no-fail-fast --jobs 2` | Formatting, lints and all tests |
| `version` | Runs the version script's own tests (`python3 -m unittest discover -s dev -v`), then `dev/version.py check`, and on a pull request also `check --base origin/<base branch>` | Version agrees in every place and is higher than the base branch's |
| `cargo-sources` | Regenerates `cargo-sources.json` from `Cargo.lock` with a pinned upstream generator and fails if `git diff` shows any change | The Flatpak crate list matches `Cargo.lock` exactly |
| `flatpak` | Builds the manifest with `flatpak-builder` in Flathub's `flatpak-github-actions:gnome-50` container (privileged, so the bubblewrap sandbox can start), bundles it as `flywheel.flatpak` and uploads it as the `flywheel-flatpak` artifact | The app builds offline from the listed crates |
| `release` | Runs only on a push to `main`, after `checks`, `cargo-sources` and `flatpak`; makes the tag and the GitHub Release | See below |

Choices in the `checks` job that look odd but are deliberate, each explained in a comment in the workflow:

- The build runs on the runner itself because the runner's Ubuntu image has GTK 4.14 and libadwaita 1.8 or newer in apt. If `ubuntu-latest` ever moves to an image with older libraries, the build fails on missing symbols.
- Rust comes from the runner image, not apt, because apt's `rustc` is older than the workspace's `rust-version`; the clippy and rustfmt components are added with `rustup` so the job does not depend on the image having them.
<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `CARGO_INCREMENTAL` is `0` and the dev profile keeps line tables only (`[profile.dev] debug = "line-tables-only"` in `Cargo.toml`), because disk filled up while the many UI test binaries linked. `--jobs 2` stops the linker from being killed for memory. Each UI test links the whole app library into its own binary, so the saving adds up (see [Workspace Architecture](/openwiki/architecture/workspace-overview.md)).
- The cargo steps never use `sudo`, so file-permission-dependent tests run as a non-root user, the way they do on a developer's account.

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The `version` job is advisory until the `main` branch ruleset requires it: a failing run does not yet block a merge. Coverage is not measured in CI, because the test job already runs close to the runner's disk limit; `dev/coverage.sh` is a local tool (see [Test Strategy](/openwiki/testing/test-strategy.md)).

## One version in three places: `dev/version.py`

The version appears in the workspace `Cargo.toml`, in the entries of the workspace crates in `Cargo.lock`, and in the single `<release>` element of the metainfo file. `dev/version.py` bumps and checks all three together, using only the standard library.

- **`bump patch | minor | X.Y.Z [--date YYYY-MM-DD]`** computes the next version (`patch` raises the last part; `minor` raises the middle part and zeroes the patch; an exact `X.Y.Z` must be three numbers with no leading zeros), then rewrites the workspace version, every workspace member's `Cargo.lock` entry and the metainfo release's `version` and `date` attributes, and prints `old -> new`. The date defaults to today and must be a real calendar date.
- **The edits are text edits, not parse-and-write.** The script replaces the value at the exact offset it found, because re-serialising TOML or XML would reorder keys, drop comments and change quoting and hide the one changed line in the diff. All new texts are computed before any file is written, so a validation error (a missing table, two `<release>` elements, a `Cargo.lock` with zero or several entries for a member) prints one `error:` line and leaves every file untouched. A lock entry counts as a workspace member's only when it has no `source` line, so a registry crate with the same name is skipped.
- **`check`** exits non-zero and names each place that differs from `Cargo.toml`: a `Cargo.lock` entry, or the metainfo release. With `--base <git revision>` it also reads that revision's `Cargo.toml` through `git show` and requires the workspace version to be strictly higher, comparing the three parts as numbers (so `0.10.0` is higher than `0.9.0`).

The rule that feeds this tool, stated in the README and the repository's `AGENTS.md`, is one bump per pull request and per direct push to `main`, docs-only and CI-only changes included: `minor` for a new feature or for a change to what a user keeps (the workout file format, the settings file), `patch` for everything else. Renovate does not bump, so the maintainer bumps its pull requests (see below).

`dev/test_version.py` builds fixture trees in a temporary directory and drives the script through its command line. It covers every place a bump rewrites and that nothing else changes, `minor` and exact versions, today's date, bad arguments and malformed inputs leaving files untouched, a consistent tree, a mismatch naming each place, and `--base` using a real temporary git repository. It needs Python 3.9 or newer and `git`.

## From push to release: `release_plan.py` and the `release` job

Every version that reaches `main` gets a tag `v<version>` and a GitHub Release with `flywheel.flatpak` attached, so no one makes a release by hand. The `release` job (write permission to contents, only on a push to `main`) does this in three steps:

1. **Read the version** from `cargo metadata --no-deps --locked` for the `flywheel` package, form the tag `v<version>`, and look up which commit the tag already points at with `git ls-remote`. Both the lightweight tag line and an annotated tag's `^{}` line are requested and sorted so the last line is always a commit. The step runs under `shell: bash` so a failed `ls-remote` fails the step instead of looking like a tag that does not exist.
2. **Decide** with `dev/release_plan.py --tag --commit --tag-commit`, a pure function of its arguments with no network and no git: it prints `create` when there is no tag commit, `skip` (with a notice) when the tag already points at this same commit (a re-run), and exits 1 with an error naming both commits when the tag points elsewhere. That last case means two changes landed with the same version, so the later one is stopped from shipping without a release, and the fix is to raise the version with `dev/version.py` and push again. Comparison ignores case and surrounding whitespace.
3. **Publish** when the action is `create`: download the `flywheel-flatpak` artifact that the `flatpak` job of the same run built, then `gh release create "$TAG" bundle/flywheel.flatpak --target "$GITHUB_SHA" --title "$TAG" --generate-notes`. The bundle is downloaded, never rebuilt, so the release carries exactly the file that was built and checked, and GitHub generates the notes from pull request titles.

`release` does not list `version` in its `needs`, which is fine: an unbumped push fails in step 2 anyway. `dev/test_release_plan.py` drives the script through its command line for the create, skip, case-insensitive skip and mismatch-fails cases.

A release is installed with `flatpak install --user flywheel.flatpak` after adding the Flathub remote, because the app needs the GNOME 50 runtime. The bundle downloads without a GitHub login and outlives the CI artifact's retention period.

## Flatpak packaging

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The manifest at the repository root is **human-written by project policy** (see [Repository Conventions](/openwiki/operations/repository-conventions.md)): this page describes it so agents can reason about it, and any change to it is the maintainer's. What it contains:

- Runtime `org.gnome.Platform` and SDK `org.gnome.Sdk`, both version 50, with the `rust-stable` SDK extension; the command is `flywheel`.
<!-- openwiki: broken internal link [/openwiki/trainer/ftms-bluez-backend.md] link "/openwiki/trainer/ftms-bluez-backend.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `finish-args` that grant IPC, Wayland with an X11 fallback, GPU access (`--device=dri`) and talk access to the system bus name `org.bluez`. Nothing else is granted, in line with the BlueZ-only trainer link ([FTMS over BlueZ](/openwiki/trainer/ftms-bluez-backend.md)); the build itself requests no network.
- One module of build system `simple`, with `CARGO_NET_OFFLINE` set. Its commands fetch crates offline, run `cargo build --offline --release --locked`, and install the binary, the desktop file, the metainfo and the scalable and symbolic icons under the app id.
- Sources are the repository directory (skipping `target`, `.git`, `.flatpak-builder`, `build-dir` and `repo`) plus `cargo-sources.json`.

<!-- openwiki: broken internal link [/openwiki/operations/repository-conventions.md] link "/openwiki/operations/repository-conventions.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Flywheel is not on Flathub: the README states that the manifest is not a Flathub submission and the build is local and for the user to install. Flathub's rules on generative AI that would apply to a submission are summarised in [Repository Conventions](/openwiki/operations/repository-conventions.md).

### `cargo-sources.json`

The sandboxed build has no network, so `cargo-sources.json` lists every crate in `Cargo.lock` with its URL, SHA-256 and vendor destination, and `flatpak-builder` downloads them before the build starts. The file is generated and must be committed together with any `Cargo.lock` change. The generator is `flatpak-cargo-generator.py` from `flatpak-builder-tools`, pinned to one upstream commit with version ranges for `aiohttp`, `PyYAML` and `tomlkit`; the README section "Regenerating `cargo-sources.json`" and the `cargo-sources` CI job contain the same commands and the same pins, so a change to either must be made in both places. The offline build alone catches a crate that is missing from the list, but not one that stays after `Cargo.lock` drops it, which is why the CI job regenerates and compares: on an unchanged lock the output is byte-identical.

### Metainfo, desktop file and icons

`data/` holds the AppStream metainfo (a desktop application with a CC0 metadata licence, a GPL-3.0-or-later project licence, a summary, the Sports category, an OARS 1.1 content rating, a launchable desktop id, the project's homepage, bug tracker and source URLs, and the developer's public name), the desktop entry (`Exec=flywheel`, categories GNOME, GTK and Sports) and two icons (scalable and symbolic) that are also listed in `flywheel.gresource.xml` so the app can load them from its own resources. The metainfo's `<releases>` holds exactly one `<release>` element, which `version.py` rewrites in place on every bump rather than appending, and it refuses to run if it finds any other count.

## Dependency updates: Renovate

`renovate.json` extends the recommended preset for the `cargo` and `github-actions` managers only, opens a dependency dashboard, enables OSV vulnerability alerts, waits 7 days after a release before proposing it, never automerges and prunes stale branches. Minor and patch crate updates are grouped into one pull request that arrives before 6 am UTC on Mondays, while major updates each get their own pull request. The Flathub CI image `ghcr.io/flathub-infra/flatpak-github-actions` is excluded, because its `gnome-50` tag has to move together with the runtime version in the manifest, which is done by hand.

Renovate does not regenerate `cargo-sources.json` and does not bump the version. A pull request that changes `Cargo.lock` is fixed up by the maintainer in one push that regenerates the list and bumps the version (Renovate stops updating a branch once someone pushes to it, so the pull request then merges as pushed); a pull request that only changes a pinned action gets a push of its own that carries just the bump.
