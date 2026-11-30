---
type: reference
title: Repository Conventions and Domain Decisions
description: Contribution, privacy, terminology, domain decisions, and agent workflow rules for Flywheel.
tags: [contributing, privacy, domain-decisions, agent-workflows]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T18:57:33.148Z
sources:
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-44d77985ad29194abad2384a
    resource: repo://.coderabbit.yaml
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-6d4b4e707b8d60b6ccfa3425
    resource: repo://.github/workflows/openwiki-update.yml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-9deef22a95c94660f95966a6
    resource: repo://crates/flywheel-core/tests/export_fidelity.rs
  - id: openwiki-source-5a62296dd847b5dad0723106
    resource: repo://crates/flywheel/src/trainer_status.rs
  - id: openwiki-source-e8caecafb1a44b15cbd037b0
    resource: repo://crates/flywheel/src/workspace.rs
  - id: openwiki-source-8bfa5eff3df0906efe1ed383
    resource: repo://crates/flywheel/tests/import_export_ui.rs
  - id: openwiki-source-911932f5dc63d5ea4b710949
    resource: repo://dev/release_plan.py
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-0c529840ea5fcce732b32279
    resource: repo://docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md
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
generated: { by: "openwiki/0.9.0", at: "2026-11-30T18:57:33.148Z" }
---

# Repository Conventions and Domain Decisions

The binding rules live in `AGENTS.md` at the repository root; `.coderabbit.yaml`, `GLOSSARY.md`, `docs/adr/` and `docs/agents/` hold the detail it points to. This page restates them as they stand so a contributor or an agent can find the rule before touching a file. The mechanics behind the versioning and release rules are in [CI, Versioning, Release and Flatpak Packaging](ci-and-release.md), and a map of the whole wiki is in [Quickstart](../quickstart.md).

## The repository is public

Everything committed or filed is public. The rule is to write placeholders for anything personal and to use synthetic or anonymised data in test fixtures: no real names, emails, user IDs, hostnames, IP addresses, tokens, or Bluetooth device addresses and serial numbers. Real hosts and credentials stay in the local environment (the git remote, the user's `~/.config`), never in a file in the tree. The trainer code follows the same line: a trainer's ID is a Bluetooth address on real hardware, so the trainer link types print nothing of their trainer in `Debug` output and tests assert it ([Ride Screen](../app/ride-screen.md)).

Every agent-written commit carries a `Co-Authored-By` trailer, so AI involvement stays traceable from history.

## Flathub's generative-AI policy

`AGENTS.md` records two rules taken from Flathub's generative AI policy, with the date it was last checked:

- The Flatpak manifest and the Flathub submission (its pull request, commit messages, description, review comments and replies) are **human-written**. Agents may research, explain and debug them, and the human writes them. This is why the manifest `io.github.lcs_crr.Flywheel.yml` is excluded from automated review and why this wiki describes it without proposing edits ([CI, Versioning, Release and Flatpak Packaging](ci-and-release.md)).
- AI-generated code and docs are **disclosed at submission**, and the `Co-Authored-By` trailer on every agent-written commit is how that disclosure is traced from history.

Flywheel is not on Flathub today, so these rules constrain what an agent may do to the manifest and to any future submission, not an existing one.

## One version bump per change

- For changes requiring a bump, before committing run `python3 dev/version.py bump minor` for a new feature or a change to what a user keeps (the workout file format, the settings file), or `python3 dev/version.py bump patch` for everything else, docs, tests and CI included.
- Every pull request gets exactly one bump, as does every push straight to `main`, except for the automated pull requests below. The bump is once per change, not once per commit.
- The CI `version` job checks that the version places (`Cargo.toml`, `Cargo.lock`, the metainfo release) agree, and compares non-exempt pull requests with the base branch. A non-exempt push to `main` whose version already has a tag on another commit fails the release job.
- Renovate pull requests and the OpenWiki update workflow's `openwiki/update` pull requests get no bump. The required version job still checks consistency but skips the base comparison; when the existing version tag points at another commit, the release job skips their merges and the changes ship in the next raised version. If the tag is absent, the release planner creates it even for an exempt change. Renovate changes to `Cargo.lock` still require a human to regenerate and commit `cargo-sources.json`; the OpenWiki commit still carries its `Co-Authored-By` trailer. CI identifies exemptions by both bot author and branch.

## CodeRabbit

CodeRabbit reviews pull requests and is configured in `.coderabbit.yaml`. It **only comments and never pushes commits**: autofix, unit-test generation, simplify, CI fix and merge-conflict resolution are all disabled, so the trailer rule keeps holding. It uses the `chill` profile, produces no poem, does not review drafts, and skips Renovate's pull requests. Paths left out of review are the Flatpak manifest (human-written), the two generated lock files (`Cargo.lock`, `cargo-sources.json`, checked by CI) and the vendored agent skills (`.agents/`, `skills-lock.json`). The docstring pre-merge check is off. Its comments are suggestions to weigh, not instructions.

The configuration also gives each crate a review brief that mirrors the architecture ([Workspace Architecture](../architecture/workspace-overview.md)):

- **`flywheel-core`** has no GTK or Bluetooth dependency and should stay that way; targets are whole percent of FTP; watch for rounding and overflow in percent-to-watts conversion, division by zero, off-by-one block and interval boundaries and ride-clock behaviour across countdown, pause and resume; workout files and ERG imports are untrusted input and must return an error, never panic; use the glossary's terms.
- **`flywheel-trainer`** controls the trainer through FTMS only behind the `Trainer` trait; watch for unchecked lengths, flags and endianness in notifications, control-point requests sent before control is granted or without waiting for the response, reconnects that leave stale state, and tasks not cancelled when the ride ends; features a trainer lacks should be reported at connect; say what a reviewer should test by hand on a real trainer.
- **`flywheel`** is the GTK4, libadwaita and relm4 interface; watch for reference cycles from closures holding strong clones, GTK calls off the main thread, blocking work on the main loop, and timers or handlers that outlive their component or keep firing while a ride is paused; a behaviour change should come with a Broadway interface test ([Test Strategy](../testing/test-strategy.md)).

`AGENTS.md`, `GLOSSARY.md` and `docs/adr/*.md` are registered as code guidelines, so CodeRabbit reads them as the project's standards.

## Glossary and ADRs

`GLOSSARY.md` defines the project's vocabulary in three groups (Language, Workouts, Riding), with synonyms to **avoid** for many entries. For example the person is the *Rider* (avoid "user" or "athlete"), a *Workout* is not a "session" or "plan", a *Ride* is one execution of a workout, *Intensity* is the ride-wide scale that the rider nudges, and *Power trace* is the drawn line while *Power log* is the raw FTP-test samples kept for scoring. Pages and code in this wiki use the glossary's terms; see [Workout and Block Model](../domain/workout-model.md) and [Ride Engine](../domain/ride-engine.md) for the two largest vocabularies.

`docs/adr/` holds four decision records, each explaining options and consequences:

1. **0001 — FTP-relative targets**: store whole percent of FTP and resolve watts when needed, so workouts rescale. ERG import converts watts at the current FTP and reports the loss of original watts; ERG export uses current FTP. Free-ride blocks have no target.
2. **0002 — FTMS only**: standard Bluetooth FTMS controls the trainer; unsupported features are reported at connect and trainers without FTMS are unsupported. The `Trainer` trait permits a fake in tests; proprietary protocols and ANT+ are not alternatives for trainer control.
3. **0003 — real interface components**: Broadway tests drive actual relm4 widgets with a fake trainer; core logic is tested without GTK, while real Bluetooth still needs a manual trainer check.
4. **0004 — report harmless export loss**: export writes the file when only step names or notes cannot be represented, reporting counts of what was left out, but refuses unsupported settings such as power ranges, open-ended steps or stepped ramps, as well as an MRC or ERG workout description. Names a format restores on reopening are not reported. `export_workout` returns text and loss notes; the app shows the notice only after a successful write. Export fidelity and interface tests cover both the notice and refusal paths.

How they shape the code is in [Workspace Architecture](../architecture/workspace-overview.md). The repository is single-context, so there is one `GLOSSARY.md` and one `docs/adr/` at the root. The agent-facing note in `docs/agents/domain.md` tells skills to read the glossary and any ADR that touches the area before exploring, to proceed silently if a file does not exist, to use the glossary's vocabulary in titles and test names, and to say so explicitly when an output contradicts an ADR instead of silently overriding it.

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

`.agents/skills/` holds agent skills vendored at pinned upstream commits, with their hashes recorded in `skills-lock.json`, and `.claude/skills/` links each of them in by symlink. CodeRabbit leaves `.agents/` and the lock file out of review.

The `OPENWIKI:START` / `OPENWIKI:END` section in `AGENTS.md` describes the generated `openwiki/` index as optional just-in-time context, not startup reading. Do not enumerate, preload or search wikis at task start. Retrieve when requested, when unfamiliar architecture or dependencies materially affect the task, or when source inspection leaves an important uncertainty; stop when the question is grounded. Use `openwiki_search` and `openwiki_read` when available; if search returns `workspace_required`, ask which listed workspace to use and retry with its ID. Discover membership with `openwiki_list_workspaces` or `openwiki_list_wikis` when needed. Without retrieval tools, start at [Quickstart](../quickstart.md) and follow relevant links.

Source code and tests are authoritative; unknowns and review items in a brief are verification gaps, not automatic requirements. Prefer the narrowest quiet validation that proves the change and preserve complete failure output. Refresh generated pages through the documented maintenance process, checking its configuration and completed runs before relying on automatic updates; do not hand-edit them unless explicitly asked. The scheduled or manually dispatched update workflow keeps only `openwiki/` changes, opens a PR and, on success, dispatches CI and rebase-merges only if the tested PR head and main have not moved. If generation fails and leaves wiki changes, the workflow opens a PR preserving completed pages rather than auto-merging it.

## Local build and test conventions that agents rely on

- `.cargo/config.toml` runs every binary cargo builds for a Unix target through `dev/test-run.sh`, which gives test binaries temporary data, cache and config folders, so tests never touch the developer's own data or settings ([Test Strategy](../testing/test-strategy.md)).
- `coverage-ratchet.txt` records a reference library line-coverage total measured locally by `dev/coverage.sh` and `tarpaulin.toml`. CI does not run coverage, so nothing fails below it; the number is raised when a change raises the total.
- `.gitignore` keeps the Flatpak local build state (`.flatpak-builder/`, `build-dir/`, `repo/`, `*.flatpak`) out of the tree.
