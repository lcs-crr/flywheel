---
type: operations
title: CI, Versioning, Release and Flatpak Packaging
description: CI checks, version consistency, release decisions, Flatpak artifacts, dependency updates and automated OpenWiki maintenance.
tags: [ci, github-actions, versioning, release, flatpak, cargo-sources, renovate, metainfo, openwiki]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-6d4b4e707b8d60b6ccfa3425
    resource: repo://.github/workflows/openwiki-update.yml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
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
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# CI, Versioning, Release and Flatpak Packaging

Flywheel's CI, version scripts, Flatpak manifest and generated crate list work together to check and ship the application. See [Repository Conventions](repository-conventions.md) for contributor rules, [Test Strategy](../testing/test-strategy.md) for test execution, and [Quickstart](../quickstart.md) for navigating the wiki.

## The CI workflow

`.github/workflows/ci.yml` runs on pushes to `main`, every pull request and manual dispatch. Pushes are limited to `main` so a PR branch is not tested twice. The workflow token defaults to read-only contents; only `release` requests contents write, plus pull-request read for its exemption lookup. Third-party actions are pinned to full commit SHAs.

| Job | What it does | Gate |
| --- | --- | --- |
| `checks` | Installs GTK 4 and libadwaita development packages, `gtk4-broadwayd` and `dbus-daemon`; runs `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --no-fail-fast --jobs 2` | Formatting, lints and tests |
| `version` | Runs `python3 -m unittest discover -s dev -v` and `dev/version.py check`; on non-exempt PRs also checks against the fetched base branch | Consistent versions and, except for exempt PRs, a version higher than the base |
| `cargo-sources` | Regenerates `cargo-sources.json` from `Cargo.lock` with a pinned generator and fails on a diff | Flatpak crate list matches the lockfile |
| `flatpak` | Builds the manifest in Flathub's privileged `gnome-50` container, bundles `flywheel.flatpak` and uploads `flywheel-flatpak` | Offline build succeeds; bundle is available as a run artifact |
| `release` | Runs after `checks`, `cargo-sources` and `flatpak` on a push or manual dispatch on `main` | Creates, skips or fails the release as described below |

The `version` job is required by the `main` ruleset according to the workflow. It skips only the base fetch and comparison, not the job, for PRs authored by `renovate[bot]` with a head branch starting `renovate/`, or by `github-actions[bot]` with head branch exactly `openwiki/update`. Both author and branch must match; script tests and consistency checks still run. The release job uses the same identity rules for merged PRs, so change the two rules together. Manual dispatch on a branch is not a PR event and does not perform the PR base comparison.

Choices in `checks` are deliberate:

- The build runs on the runner because its Ubuntu image supplies GTK 4.14 and libadwaita 1.8 or newer. An image with older libraries can fail on missing symbols. Rust comes from the image rather than apt, whose `rustc` is older than the workspace's `rust-version`; `rustup` adds clippy and rustfmt.
- `CARGO_INCREMENTAL=0` and `[profile.dev] debug = "line-tables-only"` save disk while linking UI tests; `--jobs 2` limits linker memory use. Each UI test links the app library into its own binary (see [Workspace Architecture](../architecture/workspace-overview.md)).
- Cargo steps do not use `sudo`, so file-permission tests run as a non-root user. CI does not measure coverage because disk is tight; `dev/coverage.sh` is a local tool (see [Test Strategy](../testing/test-strategy.md)).

## One version in three places: `dev/version.py`

The version appears in the workspace `Cargo.toml`, workspace crate entries in `Cargo.lock`, and the single metainfo `<release>`. The standard-library script bumps and checks them together.

- **`bump patch | minor | X.Y.Z [--date YYYY-MM-DD]`** raises the patch, raises the minor and zeroes the patch, or sets an exact three-part version without leading zeros. It rewrites the workspace version, each workspace lock entry and the metainfo release version and date, and prints `old -> new`. The date defaults to today and must be a real calendar date.
- **Edits preserve surrounding text.** The script replaces exact spans rather than reserialising TOML or XML. It computes all new texts before writing, so validation errors such as a missing table, multiple release elements or zero or multiple lock entries for a member leave files untouched. A workspace lock entry has no `source` line; a same-named registry crate is skipped.
- **`check`** reports places that disagree with `Cargo.toml`. With `--base <git revision>`, it also reads that revision's `Cargo.toml` using `git show` and requires a strictly higher numeric version, so `0.10.0` exceeds `0.9.0`.

The README and `AGENTS.md` require one bump per PR and per direct push to `main`, including docs-only and CI-only changes, except the two bot PR types above. Use `minor` for a new feature or a change to what a user keeps, such as workout or settings formats, and `patch` for everything else. Exempt changes ship in the next version someone raises.

`dev/test_version.py` drives the CLI against temporary fixture trees. It covers edits and unchanged surrounding text, minor and exact versions, dates, malformed input leaving files untouched, consistency failures and `--base` comparisons using a temporary git repository. The tests need Python 3.9 or newer and `git`.

## From main to release

The `release` job requires `checks`, `cargo-sources` and `flatpak`, but not `version`. It runs for a push or manual dispatch only when the ref is `refs/heads/main`; a manual run on `main` can retry a failed push release, while a dispatch on another branch cannot tag it.

1. The job reads the `flywheel` package version using locked `cargo metadata`, forms `v<version>`, and looks up the remote tag with `git ls-remote`. It requests both the lightweight and annotated `^{}` lines and sorts them so the peeled commit wins. Bash pipeline failure handling prevents a failed lookup from appearing to be a missing tag.
2. Only if the tag is on a different commit, the job asks GitHub for PRs associated with the commit and checks for a merged PR with either matching bot author and branch pair. An API failure fails the step rather than granting an exemption. This also recognises a Renovate PR after a maintainer pushes a regenerated crate list to its branch.
3. `dev/release_plan.py` decides from its arguments alone, without git or network. No tag means `create`, including for an exempt PR. A tag on the same commit means `skip`; comparison ignores case and surrounding whitespace. A tag on a different commit means `skip` only for an exempt merged PR; otherwise it exits 1 naming both commits and asks for a version bump. The exemption defers shipping to the next raised version, rather than replacing the existing tag.
4. On `create`, the job downloads the same run's `flywheel-flatpak` artifact and runs `gh release create "$TAG" bundle/flywheel.flatpak --target "$GITHUB_SHA" --title "$TAG" --generate-notes`. It never rebuilds the bundle; GitHub generates notes from PR titles. A tag on the same commit causes a skip, not a repair of a missing release or asset.

```mermaid
flowchart TD
    A["Main push or manual dispatch"] --> B{"Checks, cargo sources and Flatpak pass?"}
    B -- No --> C["No release job"]
    B -- Yes --> D["Read version and look up tag"]
    D --> E{"Tag exists?"}
    E -- No --> F["Create release with run artifact"]
    E -- Yes --> G{"Tag points to this commit?"}
    G -- Yes --> H["Skip"]
    G -- No --> I["Look up merged PR exemption"]
    I --> J{"Matching bot author and branch?"}
    J -- Yes --> K["Skip and ship in next version"]
    J -- No --> L["Fail and raise version"]
```
*Release decision after a push or manual dispatch on main; lookup failures also fail the job.*

`dev/test_release_plan.py` exercises the CLI's absent and empty tags, same-commit and case-insensitive skips, conflict failure, exempt conflict skip, creation despite exemption, and invalid exemption argument. The release bundle can be installed with `flatpak install --user flywheel.flatpak` after adding the Flathub remote for the GNOME 50 runtime. It remains on the GitHub Release after the CI artifact expires.

## Flatpak packaging

The root manifest is **human-written by project policy** (see [Repository Conventions](repository-conventions.md)); agents may research and explain it, but the maintainer writes changes.

- It targets `org.gnome.Platform` and `org.gnome.Sdk` version 50 with the `rust-stable` SDK extension; the command is `flywheel`.
- `finish-args` grant IPC, Wayland with an X11 fallback, GPU access (`--device=dri`) and system bus talk access to `org.bluez`, in line with the [FTMS over BlueZ](../trainer/ftms-bluez-backend.md) link. The build requests no network.
- A single `simple` module sets `CARGO_NET_OFFLINE`, fetches crates offline, runs `cargo build --offline --release --locked`, and installs the binary, desktop file, metainfo and scalable and symbolic icons. Sources are the repository directory (excluding build and git directories) plus `cargo-sources.json`.

Flywheel is not on Flathub: the README describes the manifest as a local build, not a Flathub submission. Flathub's generative AI rules are summarised in [Repository Conventions](repository-conventions.md).

### `cargo-sources.json`

The sandboxed build has no network, so `cargo-sources.json` lists crates in `Cargo.lock` with URLs, SHA-256 checksums and vendor destinations; `flatpak-builder` downloads them before the build. Regenerate and commit it with any `Cargo.lock` change. The `flatpak-cargo-generator.py` from `flatpak-builder-tools` is pinned to an upstream commit with package ranges for `aiohttp`, `PyYAML` and `tomlkit`. The README's regeneration commands and the CI job use the same pins; change both together. The offline build catches a missing crate, but not one left after the lockfile drops it, so CI regenerates and compares the byte-identical output.

### Metainfo, desktop file and icons

`data/` holds AppStream metainfo for a desktop application with a CC0 metadata licence, GPL-3.0-or-later project licence, Sports category, OARS 1.1 content rating, desktop launchable, project URLs and developer name. The desktop entry runs `flywheel` in the GNOME, GTK and Sports categories. The scalable and symbolic icons are also in `flywheel.gresource.xml` so the app can load them from its resources. The metainfo has exactly one `<release>`; `version.py` rewrites it on a bump and refuses another count.

## Dependency updates: Renovate

`renovate.json` extends the recommended preset with only the `cargo` and `github-actions` managers, a dependency dashboard, OSV vulnerability alerts, a seven-day minimum release age, no automerge and stale-branch pruning. Minor and patch crate updates are grouped into one PR created or updated before 6 am UTC each day; major updates have separate PRs. The Flathub CI image `ghcr.io/flathub-infra/flatpak-github-actions` is excluded because its `gnome-50` tag must move with the manifest runtime by hand.

Renovate does not regenerate `cargo-sources.json` or bump the version. For a PR changing `Cargo.lock`, the maintainer regenerates and pushes the list without a version bump; Renovate stops updating a branch once someone pushes to it, so the PR merges as pushed. A PR changing only a pinned action also needs no version bump.

## Automated OpenWiki maintenance

`.github/workflows/openwiki-update.yml` runs Mondays at 08:00 UTC and on manual dispatch, but its job runs only on `main`. It serializes runs without cancelling one in progress, checks out full history, installs OpenWiki 0.9.0 with Node 26, and runs `openwiki code --update --print`. Configure the `OPENAI_API_KEY` Actions secret, `OPENWIKI_MODEL_ID` variable, and repository permission for Actions to create and approve PRs. The workflow needs contents, pull-request and actions write permissions.

After the update, even if OpenWiki fails, the workflow removes `openwiki/.run.json`, restores tracked changes and cleans untracked files outside `openwiki/`, and creates or updates the `openwiki/update` PR with only wiki paths. Its commit has a model-naming `Co-Authored-By` trailer. No changes means no PR. A failed or partial update can preserve completed pages in an open PR, but is not auto-merged and the job ends red; a maintainer may rebase-merge that progress as the next baseline.

A PR created with `GITHUB_TOKEN` does not start CI automatically. On a successful update with a PR, the workflow validates the PR number and head SHA, dispatches CI on `openwiki/update`, takes the returned run ID, verifies the run tested the PR head and waits for success. Before rebase-merging it checks that `main` still equals the workflow's starting commit, then uses `--match-head-commit` to reject a changed PR head. CI failure, an unreachable service, a moved `main` or changed head leaves the PR unmerged and the job red. The manual CI run tests the branch without releasing it; the eventual exempt merge has no release when its existing version tag points elsewhere.
