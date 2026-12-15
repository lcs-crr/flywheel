---
type: Reference
title: Repository and Agent Conventions
description: Safety, contribution, terminology, design-decision and verification conventions for Flywheel contributors and agents.
tags: [contributing, agents, safety, terminology, verification]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-15T04:19:22.990Z
sources:
  - id: openwiki-source-4f854fe8b3b2ba360222b843
    resource: repo://.agents/skills/code-review/SKILL.md
  - id: openwiki-source-47e7e8d9d6d0bdc063fe57db
    resource: repo://.agents/skills/perfect-docs/SKILL.md
  - id: openwiki-source-4905fab56ecf9fa5e1ebbf3f
    resource: repo://.cargo/config.toml
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-6d4b4e707b8d60b6ccfa3425
    resource: repo://.github/workflows/openwiki-update.yml
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-56d384abc655edff5628325d
    resource: repo://coverage-ratchet.txt
  - id: openwiki-source-0cf05a1772553798d0bfa81f
    resource: repo://crates/flywheel-core/tests/isolation.rs
  - id: openwiki-source-9ed0c4ec074831dd0fd0372b
    resource: repo://dev/coverage.sh
  - id: openwiki-source-911932f5dc63d5ea4b710949
    resource: repo://dev/release_plan.py
  - id: openwiki-source-f0d48fe038202eb11e43a150
    resource: repo://dev/test_release_plan.py
  - id: openwiki-source-cbbb6d48b4e64b0c7095d3a6
    resource: repo://dev/test-run.sh
  - id: openwiki-source-c72dd1fbbcff209c49a4ad08
    resource: repo://docs/adr/0001-targets-are-percent-of-ftp-only.md
  - id: openwiki-source-43a1a1baf69160c35416a4f1
    resource: repo://docs/adr/0002-trainer-control-through-ftms-only.md
  - id: openwiki-source-7330a82482bc0b0728fca8ab
    resource: repo://docs/adr/0003-test-the-interface-by-driving-real-components.md
  - id: openwiki-source-0c529840ea5fcce732b32279
    resource: repo://docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md
  - id: openwiki-source-af21b0ad95d49823eaa9fe49
    resource: repo://docs/adr/0005-use-system-bluetooth-connections.md
  - id: openwiki-source-b3fe9d6af6cfaa7474da6010
    resource: repo://docs/adr/0006-only-the-ramp-test-ships.md
  - id: openwiki-source-f53dff4af8904e7fd9b45752
    resource: repo://docs/adr/0007-offer-standard-power-zones.md
  - id: openwiki-source-e706cdf6ed71c3ed5f88e79f
    resource: repo://docs/agents/domain.md
  - id: openwiki-source-13dd5d4bbac0d2d6ce41730f
    resource: repo://docs/agents/issue-tracker.md
  - id: openwiki-source-5ca79d0aedcffa9b0b0c5fd2
    resource: repo://docs/agents/triage-labels.md
  - id: openwiki-source-d2dbaede6a26ece897033297
    resource: repo://GLOSSARY.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
  - id: openwiki-source-453611660ffbf02a66fa4bf3
    resource: repo://skills-lock.json
  - id: openwiki-source-a9508f162628e3bc4f135bee
    resource: repo://tarpaulin.toml
generated: { by: "openwiki/0.9.0", at: "2026-12-15T04:19:22.990Z" }
---

# Repository and Agent Conventions

The binding repository rules are in [AGENTS.md](../../AGENTS.md). The [glossary](../../GLOSSARY.md), [ADRs](../../docs/adr/) and agent notes provide domain and workflow detail. Source code and tests remain authoritative; see also [Workspace Architecture](../architecture/workspace-overview.md), [CI and Release](ci-and-release.md), and [Quickstart](../quickstart.md).

## Public data and AI disclosure

Everything committed or filed is public. Use placeholders for personal information and synthetic or anonymized fixtures: no real names, emails, user IDs, hostnames, IP addresses, tokens, Bluetooth addresses or serial numbers. Keep real hosts and credentials in the local environment, such as the git remote or `~/.config`. Keep recordings of personal rides outside the repository. Diagnostics omit Bluetooth addresses, serial numbers, trainer names and home paths, but can contain power and target values; journal output can also add a hostname. See [README diagnostics](../../README.md#diagnostics) before sharing logs.

Every agent-written commit carries a `Co-Authored-By` trailer to make AI involvement traceable. Under the Flathub generative-AI policy recorded in `AGENTS.md` (checked 2026-10-31), the Flatpak manifest and the whole Flathub submission, including its pull request, commit messages, description, review comments and replies, are human-written. Agents may research, explain and debug them; the human writes them. AI-generated code and documentation must be disclosed at submission. Flywheel is not on Flathub yet; the existing manifest builds a local bundle.

## Versioning and generated dependencies

Use `python3 dev/version.py bump minor` before committing a new feature or a change to what a rider keeps, such as the workout or settings format. Use `python3 dev/version.py bump patch` for other changes, including documentation, tests and CI. Each ordinary pull request and each direct push to `main` gets exactly one bump per change, not per commit.

The policy intends Renovate and OpenWiki update pull requests to carry no bump and ship in the next raised version. The executable CI exemption is narrower: the `version` job matches both the PR author and head branch, either `renovate[bot]` with a `renovate/` prefix or `github-actions[bot]` with exactly `openwiki/update`. It skips only the base-version comparison and still checks agreement everywhere. The OpenWiki workflow creates its PR using a GitHub App token; do not assume its actual author satisfies CI's `github-actions[bot]` test. Check the PR author and required checks before relying on the exemption.

The release job independently applies the same author-and-branch test to associated merged PRs when an existing version tag points to another commit. A matching PR skips that release; a nonmatching one fails on the collision. If the tag is absent, the job creates a release even for an otherwise exempt change. A Renovate change to `Cargo.lock` still requires a human to regenerate and commit `cargo-sources.json` on its branch, without a bump; CI checks the generated list against the lockfile.

The version tool updates the workspace version, workspace entries in `Cargo.lock` and the metainfo release together. `python3 dev/version.py check` checks agreement; `--base origin/main` additionally requires a higher version. The CI version job runs the tool's Python tests and the appropriate checks. See [CI and Release](ci-and-release.md) for the release decision and Flatpak mechanics.

## Vocabulary and design decisions

The project has one domain context: agents should read [GLOSSARY.md](../../GLOSSARY.md) and the relevant [ADRs](../../docs/adr/) before exploring. The domain note says to proceed silently if a domain document is absent, use the glossary's terms in outputs including issue titles and test names, and explicitly flag an output that contradicts an ADR rather than silently overriding it.

The glossary groups terms under Language, Workouts and Riding and gives avoided synonyms for many entries. The person is the **Rider**, not a user or athlete; a **Workout** is not a session or plan; a **Ride** is one execution of a workout. **Intensity** scales targets across a ride. A **Power trace** is the displayed line of actual power; a **Power log** is the raw samples kept to score an FTP test. A **Remembered trainer** is the last saved choice selected when its system connection becomes available; a **Previously used trainer** can remain visible as disconnected. **Standard zones** are ready-made starting choices that become ordinary editable power zones. See [Workout and Block Model](../domain/workout-model.md) and [Ride Engine](../domain/ride-engine.md).

The decisions in `docs/adr/` constrain changes:

- [0001](../../docs/adr/0001-targets-are-percent-of-ftp-only.md): workout targets are whole percentages of FTP, resolved to watts when needed. ERG imports convert watts using the current FTP; free-ride blocks have no target.
- [0002](../../docs/adr/0002-trainer-control-through-ftms-only.md): trainer control is FTMS-only behind the `Trainer` trait. Unsupported features are reported on connect, and a fake can substitute for hardware.
- [0003](../../docs/adr/0003-test-the-interface-by-driving-real-components.md): interface tests drive real relm4 components under Broadway with a fake trainer; actual Bluetooth behavior requires a real trainer and a manual check.
- [0004](../../docs/adr/0004-export-leaves-out-step-names-and-notes-and-says-so.md): export reports omitted step names and notes, but refuses losses that would change how a workout rides.
- [0005](../../docs/adr/0005-use-system-bluetooth-connections.md): GNOME Bluetooth Settings owns discovery and the link; Flywheel uses it for FTMS. A dropped link pauses a ride, and the rider chooses when to resume after the same trainer returns and control is regained. Stop using a trainer leaves Bluetooth connected; forgetting it also removes its saved choice.
- [0006](../../docs/adr/0006-only-the-ramp-test-ships.md): only the ramp FTP test ships; a rider can duplicate it into an editable workout.
- [0007](../../docs/adr/0007-offer-standard-power-zones.md): Preferences offers six-, seven- and eight-zone choices. Applying one replaces the current zones, with confirmation if the list is nonempty; the resulting FTP-relative zones are editable, saved settings, not a live binding to the choice.

## Issue tracker and triage

Issues live on GitHub in the repository behind `origin`, accessed with the `gh` CLI. The [issue-tracker note](../../docs/agents/issue-tracker.md) requires `gh` 2.94 or later for sub-issue and blocking flags. Before the first write of a session, check the target with `gh repo view --json nameWithOwner`: in a fork, `gh` may otherwise target the upstream parent. Never print the token; report a 403 or missing scope rather than retrying. `repo` is needed for issues, labels and pull requests, and merging a workflow change also needs `workflow`.

- Refer to a ticket in a commit or pull request as `For #<number>`, not `Closes #<number>` or another closing keyword. Post the completion explanation before closing; for work merged by rebase, cite the commit ID visible in `git log origin/main` after the merge, not the branch ID. Use `--reason "not planned"` when appropriate.
- Use GitHub's native sub-issues and blocking dependencies. Zero open blockers means a ticket can start. The wayfinder convention uses a map issue and child tickets, assignment to claim work, and a resolution comment, close and map update.
- Renovate's **Dependency Dashboard** belongs to Renovate: do not triage, edit, comment on or close it. External pull requests are not a triage request surface.
- [Triage labels](../../docs/agents/triage-labels.md) map the five roles one-to-one: `needs-triage` (maintainer evaluation), `needs-info` (waiting on reporter), `ready-for-agent` (fully specified for unattended work), `ready-for-human` (human implementation) and `wontfix` (not actioned).

## Agent skills and OpenWiki

Agent skills are vendored under `.agents/skills/`, with upstream commits and computed content hashes recorded in [skills-lock.json](../../skills-lock.json). The resynced lock also records each skill's upstream source and path; it is provenance, not evidence that every tool proposed by a skill is configured in this repository. For example, [code-review](../../.agents/skills/code-review/SKILL.md) separates standards and spec reviews, while [perfect-docs](../../.agents/skills/perfect-docs/SKILL.md) describes a target documentation system and checks. Those skill recommendations do not themselves add checks to CI; consult the actual workflow before relying on one.

The `OPENWIKI:START`/`OPENWIKI:END` section in `AGENTS.md` treats generated `openwiki/` as optional, just-in-time context, not startup reading. Retrieve it when asked, when unfamiliar architecture or dependency behavior materially affects the task, or when source inspection leaves an important uncertainty. If retrieval tools are unavailable, start at [Quickstart](../quickstart.md). Prefer the narrowest quiet validation that proves the change and preserve complete failure output. Refresh generated pages through the documented maintenance process rather than hand-editing unless explicitly asked; check workflow configuration and completed runs before relying on automatic updates.

The [OpenWiki update workflow](../../.github/workflows/openwiki-update.yml) runs on a Monday schedule or manual dispatch on `main`, confines its PR to `openwiki/`, and leaves it open for review. A failed generation can leave a partial PR for review and then fails the job. It uses an App token to create or update the PR, but does not dispatch or wait for CI or merge it. The README's older description of automatic CI dispatch and merging does not match the executable workflow. See [CI and Release](ci-and-release.md#automated-openwiki-updates) for setup, failure handling and the author-and-branch caveat.

## Local verification and isolation

Run the relevant focused checks first; the repository's usual checks are `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked`. The version script's tests run with `python3 -m unittest discover -s dev`. See [Test Strategy](../testing/test-strategy.md) for the test layers and hardware boundaries.

On Unix, Cargo routes binaries through `dev/test-run.sh`. The runner recognizes test binary paths, starts them with temporary XDG data, cache and config folders and a nonexistent session bus socket, then removes the scratch directory; non-test binaries such as `cargo run` pass through unchanged. UI tests start their own session bus and Broadway display. `crates/flywheel-core/tests/isolation.rs` checks the temporary paths and dead bus, protecting developer data and keyrings.

`dev/coverage.sh` runs Tarpaulin locally and supplies the same isolation because Tarpaulin bypasses the Cargo runner. [coverage-ratchet.txt](../../coverage-ratchet.txt) records the library reference total, currently 93.04%; raise it when a change increases the total. CI does not measure or enforce it. The library total excludes the wholly system-bound `bluez.rs` and `screen_keeper.rs`, reported separately; system-bound code in mixed files remains in the total. Flatpak local build state and bundles are ignored by Git.
