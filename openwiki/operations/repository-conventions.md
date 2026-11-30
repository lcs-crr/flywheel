---
type: "Reference"
title: "Repository Conventions and Agent Rules"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-11-29T20:44:04.858Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-44d77985ad29194abad2384a
    resource: repo://.coderabbit.yaml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-e706cdf6ed71c3ed5f88e79f
    resource: repo://docs/agents/domain.md
  - id: openwiki-source-13dd5d4bbac0d2d6ce41730f
    resource: repo://docs/agents/issue-tracker.md
  - id: openwiki-source-5ca79d0aedcffa9b0b0c5fd2
    resource: repo://docs/agents/triage-labels.md
  - id: openwiki-source-d2dbaede6a26ece897033297
    resource: repo://GLOSSARY.md
  - id: openwiki-source-453611660ffbf02a66fa4bf3
    resource: repo://skills-lock.json
  - id: openwiki-source-a9508f162628e3bc4f135bee
    resource: repo://tarpaulin.toml
generated: { by: "claude-code", at: "2026-11-29T20:44:04.858Z" }
---


# Repository Conventions and Agent Rules

<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/quickstart.md] link "/openwiki/quickstart.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The binding rules live in `AGENTS.md` at the repository root; `.coderabbit.yaml`, `GLOSSARY.md`, `docs/adr/` and `docs/agents/` hold the detail it points to. This page restates them as they stand so a contributor or an agent can find the rule before touching a file. The mechanics behind the versioning and release rules are in [CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md), and a map of the whole wiki is in [Quickstart](/openwiki/quickstart.md).

## The repository is public

<!-- openwiki: broken internal link [/openwiki/app/ride-screen.md] link "/openwiki/app/ride-screen.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
Everything committed or filed is public. The rule is to write placeholders for anything personal and to use synthetic or anonymised data in test fixtures: no real names, emails, user IDs, hostnames, IP addresses, tokens, or Bluetooth device addresses and serial numbers. Real hosts and credentials stay in the local environment (the git remote, the user's `~/.config`), never in a file in the tree. The trainer code follows the same line: a trainer's ID is a Bluetooth address on real hardware, so the trainer link types print nothing of their trainer in `Debug` output and tests assert it ([Ride Screen](/openwiki/app/ride-screen.md)).

Every agent-written commit carries a `Co-Authored-By` trailer, so AI involvement stays traceable from history.

## Flathub's generative-AI policy

`AGENTS.md` records two rules taken from Flathub's generative AI policy, with the date it was last checked:

<!-- openwiki: broken internal link [/openwiki/operations/ci-and-release.md] link "/openwiki/operations/ci-and-release.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- The Flatpak manifest and the Flathub submission (its pull request, commit messages, description, review comments and replies) are **human-written**. Agents may research, explain and debug them, and the human writes them. This is why the manifest `io.github.<owner>.Flywheel.yml` is excluded from automated review and why this wiki describes it without proposing edits ([CI, Versioning, Release and Flatpak Packaging](/openwiki/operations/ci-and-release.md)).
- AI-generated code and docs are **disclosed at submission**, and the `Co-Authored-By` trailer on every agent-written commit is how that disclosure is traced from history.

Flywheel is not on Flathub today, so these rules constrain what an agent may do to the manifest and to any future submission, not an existing one.

## One version bump per change

- Before committing, run `python3 dev/version.py bump minor` for a new feature or a change to what a user keeps (the workout file format, the settings file), or `python3 dev/version.py bump patch` for everything else, docs, tests and CI included.
- Every pull request gets exactly one bump, and so does every push straight to `main`. The bump is once per change, not once per commit.
- The CI `version` job fails a pull request whose version is not higher than `main`'s or whose places (`Cargo.toml`, `Cargo.lock`, the metainfo release) disagree. A push to `main` whose version already has a tag on another commit fails the release job.
- Renovate pull requests are bumped by the maintainer: in the same push that regenerates `cargo-sources.json` when the pull request changes `Cargo.lock`, and in a push of its own when it only changes a workflow file.

## CodeRabbit

CodeRabbit reviews pull requests and is configured in `.coderabbit.yaml`. It **only comments and never pushes commits**: autofix, unit-test generation, simplify, CI fix and merge-conflict resolution are all disabled, so the trailer rule keeps holding. It uses the `chill` profile, produces no poem, does not review drafts, and skips Renovate's pull requests. Paths left out of review are the Flatpak manifest (human-written), the two generated lock files (`Cargo.lock`, `cargo-sources.json`, checked by CI) and the vendored agent skills (`.agents/`, `skills-lock.json`). The docstring pre-merge check is off. Its comments are suggestions to weigh, not instructions.

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
The configuration also gives each crate a review brief that mirrors the architecture ([Workspace Architecture](/openwiki/architecture/workspace-overview.md)):

- **`flywheel-core`** has no GTK or Bluetooth dependency and should stay that way; targets are whole percent of FTP; watch for rounding and overflow in percent-to-watts conversion, division by zero, off-by-one block and interval boundaries and ride-clock behaviour across countdown, pause and resume; workout files and ERG imports are untrusted input and must return an error, never panic; use the glossary's terms.
- **`flywheel-trainer`** controls the trainer through FTMS only behind the `Trainer` trait; watch for unchecked lengths, flags and endianness in notifications, control-point requests sent before control is granted or without waiting for the response, reconnects that leave stale state, and tasks not cancelled when the ride ends; features a trainer lacks should be reported at connect; say what a reviewer should test by hand on a real trainer.
<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- **`flywheel`** is the GTK4, libadwaita and relm4 interface; watch for reference cycles from closures holding strong clones, GTK calls off the main thread, blocking work on the main loop, and timers or handlers that outlive their component or keep firing while a ride is paused; a behaviour change should come with a Broadway interface test ([Test Strategy](/openwiki/testing/test-strategy.md)).

`AGENTS.md`, `GLOSSARY.md` and `docs/adr/*.md` are registered as code guidelines, so CodeRabbit reads them as the project's standards.

## Glossary and ADRs

<!-- openwiki: broken internal link [/openwiki/domain/workout-model.md] link "/openwiki/domain/workout-model.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
<!-- openwiki: broken internal link [/openwiki/domain/ride-engine.md] link "/openwiki/domain/ride-engine.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
`GLOSSARY.md` defines the project's vocabulary in three groups (Language, Workouts, Riding), and each entry lists the synonyms to **avoid**. For example the person is the *Rider* (never "user" or "athlete"), a *Workout* is never a "session" or "plan", a *Ride* is one execution of a workout, *Intensity* is the ride-wide scale that the rider nudges, and *Power trace* is the drawn line while *Power log* is the raw samples kept for FTP scoring. Pages and code in this wiki use the glossary's terms; see [Workout and Block Model](/openwiki/domain/workout-model.md) and [Ride Engine](/openwiki/domain/ride-engine.md) for the two largest vocabularies.

`docs/adr/` holds three decision records, each short with its options and consequences:

1. **0001**: power targets are a whole percent of FTP, never absolute watts (ERG imports are converted at the FTP current at import time, and free-ride blocks are the one kind outside the rule).
2. **0002**: trainer control through FTMS only.
3. **0003**: test the interface by driving real components under Broadway.

<!-- openwiki: broken internal link [/openwiki/architecture/workspace-overview.md] link "/openwiki/architecture/workspace-overview.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
How they shape the code is in [Workspace Architecture](/openwiki/architecture/workspace-overview.md). The repository is single-context, so there is one `GLOSSARY.md` and one `docs/adr/` at the root. The agent-facing note in `docs/agents/domain.md` tells skills to read the glossary and any ADR that touches the area before exploring, to proceed silently if a file does not exist, to use the glossary's vocabulary in titles and test names, and to say so explicitly when an output contradicts an ADR instead of silently overriding it.

## Issue tracker and triage labels

Issues live on GitHub in the repository behind `origin`, accessed with the `gh` CLI (`docs/agents/issue-tracker.md`). The conventions that matter to an agent:

- **Target and scopes**: file issues only into this repository (in a fork `gh` can default to the upstream parent, so check with `gh repo view --json nameWithOwner` before the first write of a session). The token needs `repo`, and merging a pull request that changes `.github/workflows/` also needs `workflow`; a 403 or missing-scope error is reported to the user instead of retried. The token is never printed.
- **Referencing a ticket**: a commit or pull request cites it as `For #<number>`, never with a closing keyword such as `Closes #<number>`, because a keyword closes the ticket when the pull request merges, before its completion comment exists.
- **Closing**: post the explanation with `gh issue comment`, then `gh issue close` (with `--reason "not planned"` for a ticket that will not be done). Changes land through a rebase-merge, which gives commits new IDs on `main`, so the completion comment names the ID that `git log origin/main` shows after the merge, not the branch's ID.
- **Sub-issues and blocking** use GitHub's native features (`--parent`, `--add-sub-issue`, `--add-blocked-by`), and the count of open blockers decides whether a ticket can start.
- **Renovate's "Dependency Dashboard" issue** belongs to Renovate: do not triage, edit, comment on or close it.
- **Pull requests are not a request surface** (the flag is `no`), so external pull requests are not triaged like issues.
- The file also defines the wayfinder operations (a map issue with child tickets as sub-issues, claimed by assignment and resolved by a comment, closing and an update of the map).

Triage uses the default vocabulary, mapped one-to-one by `docs/agents/triage-labels.md`: `needs-triage` (the maintainer must evaluate it), `needs-info` (waiting on the reporter), `ready-for-agent` (fully specified, ready for an unattended agent), `ready-for-human` (requires human implementation) and `wontfix` (will not be actioned).

## Vendored agent skills and OpenWiki

`.agents/skills/` holds agent skills vendored at pinned upstream commits, with their hashes recorded in `skills-lock.json`, and `.claude/skills/` links each of them in by symlink. CodeRabbit leaves `.agents/` and the lock file out of review. `AGENTS.md` also carries a section between `OPENWIKI:START` and `OPENWIKI:END` markers that tells agents the generated `openwiki/` index is optional just-in-time context, not startup reading, that source code and tests stay authoritative, and that generated pages are refreshed by the documented maintenance process and not edited by hand. That section is maintained by OpenWiki, not by a person.

## Local build and test conventions that agents rely on

<!-- openwiki: broken internal link [/openwiki/testing/test-strategy.md] link "/openwiki/testing/test-strategy.md" is root-absolute, which no real consumer resolves against the repository root (not a coding agent reading the page, not GitHub's Markdown renderer, not a local viewer); use a path relative to this file instead. Fix the href or restore the target, then delete this comment. -->
- `.cargo/config.toml` runs every binary cargo builds for a Unix target through `dev/test-run.sh`, which gives test binaries temporary data, cache and config folders, so tests never touch the developer's own data or settings ([Test Strategy](/openwiki/testing/test-strategy.md)).
- `coverage-ratchet.txt` records a reference library line-coverage total measured locally by `dev/coverage.sh` and `tarpaulin.toml`. CI does not run coverage, so nothing fails below it; the number is raised when a change raises the total.
- `.gitignore` keeps the Flatpak local build state (`.flatpak-builder/`, `build-dir/`, `repo/`, `*.flatpak`) out of the tree.
