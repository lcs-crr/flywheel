---
type: operations
title: CI, Versioning, Release and Flatpak Packaging
description: Development checks, version and release gates, Flatpak source regeneration, Renovate updates, and the automated OpenWiki update workflow.
tags: [ci, github-actions, versioning, release, flatpak, cargo-sources, renovate, openwiki]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-15T04:19:22.990Z
sources:
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-6d4b4e707b8d60b6ccfa3425
    resource: repo://.github/workflows/openwiki-update.yml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-13bbb2f8440674f4794be2f7
    resource: repo://cargo-sources.json
  - id: openwiki-source-16e6e7418602542c69565bde
    resource: repo://Cargo.lock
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
generated: { by: "openwiki/0.9.0", at: "2026-12-15T04:19:22.990Z" }
---

# CI, Versioning, Release and Flatpak Packaging

The CI workflow and scripts in `dev/` check, version and ship Flywheel; a separate workflow updates this wiki. Packaging uses the Flatpak manifest, generated crate list and desktop data, while `renovate.json` configures dependency updates. See [Repository Conventions](repository-conventions.md) for contributor policy and [Test Strategy](../testing/test-strategy.md) for test isolation and coverage.

## The CI workflow

`ci.yml` runs on a push to `main`, on every pull request, and on demand (`workflow_dispatch`). Pushes are limited to `main` so a pull request's branch is not tested twice. The token is read-only for the whole workflow, and only the `release` job asks for write access. Every third-party action is pinned to a full commit SHA with its version in a comment.

| Job | What it does | Gate |
| --- | --- | --- |
| `checks` | Installs GTK 4 and libadwaita development packages, `gtk4-broadwayd` (the display the UI tests draw on) and `dbus-daemon` from apt, then runs `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --no-fail-fast --jobs 2` | Formatting, lints and all tests |
| `version` | Runs the `dev/` Python unit tests and `dev/version.py check`; non-exempt pull requests also run `check --base origin/<base branch>` | Versions agree everywhere; non-exempt pull requests must be higher than the base |
| `cargo-sources` | Regenerates `cargo-sources.json` from `Cargo.lock` with a pinned upstream generator and fails if `git diff` shows any change | The Flatpak crate list matches `Cargo.lock` exactly |
| `flatpak` | Builds the manifest with `flatpak-builder` in Flathub's `flatpak-github-actions:gnome-50` container (privileged, so the bubblewrap sandbox can start), bundles it as `flywheel.flatpak` and uploads it as the `flywheel-flatpak` artifact | The app builds offline from the listed crates |
| `release` | Runs on a push or manual dispatch on `main`, after `checks`, `cargo-sources` and `flatpak`; decides whether to create a tag and GitHub Release | See below |

Choices in the `checks` job that look odd but are deliberate, each explained in a comment in the workflow:

- The build runs on the runner itself because the runner's Ubuntu image has GTK 4.14 and libadwaita 1.8 or newer in apt. If `ubuntu-latest` ever moves to an image with older libraries, the build fails on missing symbols.
- Rust comes from the runner image, not apt, because apt's `rustc` is older than the workspace's `rust-version`; the clippy and rustfmt components are added with `rustup` so the job does not depend on the image having them.
- `CARGO_INCREMENTAL` is `0` and the dev profile keeps line tables only (`[profile.dev] debug = "line-tables-only"` in `Cargo.toml`), because disk filled up while the many UI test binaries linked. `--jobs 2` stops the linker from being killed for memory. Each UI test links the whole app library into its own binary, so the saving adds up (see [Workspace Architecture](../architecture/workspace-overview.md)).
- The cargo steps never use `sudo`, so file-permission-dependent tests run as a non-root user, the way they do on a developer's account.

The `version` job is required by the `main` ruleset. Its exemption matches both PR author and head branch: `renovate[bot]` on a branch beginning `renovate/`, or `github-actions[bot]` on exactly `openwiki/update`. For a match it skips the base fetch and comparison, not the job or the consistency check. The release job independently applies the same author-and-branch test to associated merged PRs; a branch name alone is insufficient. In particular, do not assume a PR created using the OpenWiki App token matches the `github-actions[bot]` author condition; inspect the actual PR author. Coverage is not measured in CI because the test job is close to the runner's disk limit; `dev/coverage.sh` is a local tool (see [Test Strategy](../testing/test-strategy.md)).

## One version in three places: `dev/version.py`

The version appears in the workspace `Cargo.toml`, in the entries of the workspace crates in `Cargo.lock`, and in the single `<release>` element of the metainfo file. At this revision all three workspace members and the metainfo release agree on `0.6.3`; the release date is `2026-12-07`. `dev/version.py` bumps and checks all three places together, using only the standard library.

- **`bump patch | minor | X.Y.Z [--date YYYY-MM-DD]`** computes the next version (`patch` raises the last part; `minor` raises the middle part and zeroes the patch; an exact `X.Y.Z` must be three numbers with no leading zeros), then rewrites the workspace version, every workspace member's `Cargo.lock` entry and the metainfo release's `version` and `date` attributes, and prints `old -> new`. The date defaults to today and must be a real calendar date.
- **The edits are text edits, not parse-and-write.** The script replaces the value at the exact offset it found, because re-serialising TOML or XML would reorder keys, drop comments and change quoting and hide the one changed line in the diff. All new texts are computed before any file is written, so a validation error (a missing table, two `<release>` elements, a `Cargo.lock` with zero or several entries for a member) prints one `error:` line and leaves every file untouched. A lock entry counts as a workspace member's only when it has no `source` line, so a registry crate with the same name is skipped.
- **`check`** exits non-zero and names each place that differs from `Cargo.toml`: a `Cargo.lock` entry, or the metainfo release. With `--base <git revision>` it also reads that revision's `Cargo.toml` through `git show` and requires the workspace version to be strictly higher, comparing the three parts as numbers (so `0.10.0` is higher than `0.9.0`).

The policy in the README and `AGENTS.md` is one bump per pull request and per direct push to `main`, docs-only and CI-only changes included: `minor` for a new feature or a change to what a user keeps (such as workout or settings formats), `patch` for everything else. It intends Renovate and OpenWiki update PRs to carry no bump and ship in the next raised version, but the executable exemptions are the exact author-and-branch tests above.

`dev/test_version.py` builds fixture trees in a temporary directory and drives the script through its command line. It covers every place a bump rewrites and that nothing else changes, `minor` and exact versions, today's date, bad arguments and malformed inputs leaving files untouched, a consistent tree, a mismatch naming each place, and `--base` using a real temporary git repository. It needs Python 3.9 or newer and `git`.

## From push to release: `release_plan.py` and the `release` job

The release job runs only on `main`, for a push or a manual dispatch (which can retry a failed release). It requires `checks`, `cargo-sources` and `flatpak`, but does **not** depend on `version`; the required PR check and release decision are separate gates.

```mermaid
flowchart TD
    A["Push to main, pull request or manual dispatch"] --> B["Run checks, cargo-sources and Flatpak"]
    A --> V["Run version job independently"]
    B --> C{"Push or manual dispatch on main and three release prerequisites pass?"}
    C -- No --> D["No release job"]
    C -- Yes --> E["Read version and look up tag commit"]
    E --> F{"Tag exists?"}
    F -- No --> G["Download same-run bundle and create release"]
    F -- Yes --> H{"Tag points to this commit?"}
    H -- Yes --> I["Skip because tag is on this commit"]
    H -- No --> J["Look up merged pull requests"]
    J --> K{"Exempt bot author and branch?"}
    K -- Yes --> L["Skip and ship in a later version"]
    K -- No --> M["Fail and require a version bump"]
```

*Release decision after the three listed prerequisites; `version` is not a release dependency.*

Tag or API lookup failure fails the job rather than assuming an exemption.

1. **Read and look up.** `cargo metadata --no-deps --locked` supplies the `flywheel` package version and tag `v<version>`. `git ls-remote` requests both the lightweight tag and annotated tag's `^{}` line, sorting to select the commit. Explicit `shell: bash` makes a failed lookup fail the pipeline.
2. **Decide.** Only when the tag points to a different commit, the job asks GitHub for merged pull requests associated with `GITHUB_SHA`. It recognizes the same author and branch combinations as the version job, including a Renovate PR with a maintainer's regeneration commit. `dev/release_plan.py --tag --commit --tag-commit --exempt` makes its decision from arguments alone: a missing tag means `create`; the same commit means `skip`; a different commit means `skip` if exempt, otherwise an error naming both commits. Commit comparison ignores case and surrounding whitespace. An exemption does not prevent creation when the tag is missing.
3. **Publish on `create`.** Download the same run's `flywheel-flatpak` artifact and run `gh release create "$TAG" bundle/flywheel.flatpak --target "$GITHUB_SHA" --title "$TAG" --generate-notes`. The bundle is not rebuilt; GitHub generates the notes from pull request titles.

For a non-exempt collision, raise the version with `dev/version.py` and push again. The same-commit skip checks the tag, not whether the GitHub Release or its asset exists; a tag left behind by an incomplete publication needs separate investigation. `dev/test_release_plan.py` exercises creation, repeat runs, normalized comparisons, exempt and non-exempt collisions, and argument validation through the CLI.

A release is installed with `flatpak install --user flywheel.flatpak` after adding the Flathub remote, because the app needs the GNOME 50 runtime. The bundle downloads without a GitHub login and outlives the CI artifact's retention period.

## Flatpak packaging

The manifest at the repository root is **human-written by project policy** (see [Repository Conventions](repository-conventions.md)): this page describes it so agents can reason about it, and any change to it is the maintainer's. What it contains:

- Runtime `org.gnome.Platform` and SDK `org.gnome.Sdk`, both version 50, with the `rust-stable` SDK extension; the command is `flywheel`.
- `finish-args` that grant IPC, Wayland with an X11 fallback, GPU access (`--device=dri`) and talk access to the system bus name `org.bluez`. Nothing else is granted, in line with the BlueZ-only trainer link ([FTMS over BlueZ](../trainer/ftms-bluez-backend.md)); the build itself requests no network.
- One module of build system `simple`, with `CARGO_NET_OFFLINE` set. Its commands fetch crates offline, run `cargo build --offline --release --locked`, and install the binary, the desktop file, the metainfo and the scalable and symbolic icons under the app id.
- Sources are the repository directory (skipping `target`, `.git`, `.flatpak-builder`, `build-dir` and `repo`) plus `cargo-sources.json`.

Flywheel is not on Flathub: the README states that the manifest is not a Flathub submission and the build is local and for the user to install. Flathub's rules on generative AI that would apply to a submission are summarised in [Repository Conventions](repository-conventions.md).

### `cargo-sources.json`

The sandboxed build has no network, so `cargo-sources.json` lists every crate in `Cargo.lock` with its URL, SHA-256 and vendor destination, and `flatpak-builder` downloads them before the build starts. The file is generated and must be committed together with any `Cargo.lock` change. The generator is `flatpak-cargo-generator.py` from `flatpak-builder-tools`, pinned to one upstream commit with version ranges for `aiohttp`, `PyYAML` and `tomlkit`; the [README regeneration instructions](../../README.md#regenerating-cargo-sourcesjson) and the `cargo-sources` CI job contain the same commands and the same pins, so a change to either must be made in both places. The offline build alone catches a crate that is missing from the list, but not one that stays after `Cargo.lock` drops it, which is why the CI job regenerates and compares: on an unchanged lock the output is byte-identical.

### Metainfo, desktop file and icons

`data/` holds the AppStream metainfo (a desktop application with a CC0 metadata licence, a GPL-3.0-or-later project licence, a summary, the Sports category, an OARS 1.1 content rating, a launchable desktop id, the project's homepage, bug tracker and source URLs, and the developer's public name), the desktop entry (`Exec=flywheel`, categories GNOME, GTK and Sports) and two icons (scalable and symbolic) that are also listed in `flywheel.gresource.xml` so the app can load them from its own resources. The metainfo's `<releases>` holds exactly one `<release>` element, which `version.py` rewrites in place on every bump rather than appending, and it refuses to run if it finds any other count.

## Automated OpenWiki updates

[`.github/workflows/openwiki-update.yml`](../../.github/workflows/openwiki-update.yml) runs on Mondays at 08:00 UTC or by manual dispatch, only on `main`. Its concurrency group serializes runs without cancelling one already in progress; the job uses the `openwiki` environment and has a 120-minute timeout. It checks out full history, installs Node 26 and `openwiki@0.9.0`, then runs `openwiki code --update --print` with `OPENWIKI_PROVIDER=openai`, secret `OPENAI_API_KEY` and variable `OPENWIKI_MODEL_ID`.

```mermaid
flowchart TD
    A["Scheduled or manual run on main"] --> B["Check out history and run OpenWiki"]
    B --> C["Unless cancelled, remove transient state and scope changes to wiki"]
    C --> D["Mint GitHub App token"]
    D --> E["Create or update PR if changes exist"]
    E --> F{"OpenWiki update failed?"}
    F -- Yes --> G["Fail job after preserving available changes"]
    F -- No --> H["Leave any pull request for review"]
```

*OpenWiki update and partial-result flow; it does not wait for CI or merge the PR.*

The update step uses `continue-on-error` so completed pages can be saved even on failure. Unless cancelled, the scope step removes `openwiki/.run.json`, restores tracked changes and cleans non-ignored untracked changes outside `openwiki/`. The PR action adds only `openwiki`, uses branch `openwiki/update`, and writes a model-naming `Co-Authored-By` trailer. It creates or updates a PR when there are changes, includes the update outcome in its body, and emits a notice when a PR URL is returned. A failed update is then propagated as a failed job; review any partial PR before merging it as the next baseline. Token or PR creation failures can also fail the job and prevent preservation through a PR.

The workflow's default `GITHUB_TOKEN` permission is `contents: read`. A separate GitHub App installation token is minted from variable `OPENWIKI_APP_CLIENT_ID` and secret `OPENWIKI_APP_PRIVATE_KEY`, requesting `contents: write` and `pull-requests: write`, and is passed to the PR action. Configure the App and its installation with those permissions and make the credentials available to the `openwiki` environment. The README also instructs enabling **Allow GitHub Actions to create and approve pull requests** in repository settings.

An App-token PR can trigger the normal `pull_request` CI workflow, but the update workflow neither dispatches CI nor checks or waits for its result, checks for a moved `main`, or merges the PR. Review and merge are separate operations. The PR's actual author must match the exact exemption above if it is to skip the version comparison; the release job makes its own matching decision after merge. The [README's OpenWiki section](../../README.md#openwiki) still describes a `GITHUB_TOKEN` PR, explicit CI dispatch and automatic rebase-merge; those statements are outdated. So is the comment in `ci.yml` that says OpenWiki dispatches CI. The OpenWiki workflow's comment that the wiki has no Mermaid diagrams is also outdated; the executable install step omits the optional validation packages.

## Dependency updates: Renovate

`renovate.json` extends the recommended preset for the `cargo` and `github-actions` managers only, opens a dependency dashboard, enables OSV vulnerability alerts, waits 7 days after a release before proposing it, never automerges and prunes stale branches. Minor and patch crate updates are grouped into one pull request, created or updated daily before 6 am UTC; major updates each get their own pull request. The Flathub CI image `ghcr.io/flathub-infra/flatpak-github-actions` is excluded, because its `gnome-50` tag has to move together with the runtime version in the manifest, which is done by hand.

Renovate does not regenerate `cargo-sources.json` and its pull requests carry no version bump. For a PR that changes `Cargo.lock`, the maintainer regenerates and pushes the list without a bump. Renovate stops updating a branch once someone pushes to it, so the pull request then merges as pushed; an action-only update needs neither regeneration nor a bump.
