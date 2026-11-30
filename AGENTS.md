# Flywheel

A GTK4/libadwaita app for GNOME, written in Rust, that composes FTP-relative bike workouts and rides them on a Bluetooth bike trainer.

## Public repository

Everything committed or filed here is public. Write placeholders for anything personal, and use synthetic or anonymised data in test fixtures (no real names, emails, user IDs, hostnames, IP addresses, tokens, or Bluetooth device addresses and serial numbers). Real hosts and credentials stay in the local environment: the git remote, `~/.config`.

Every agent-written commit carries a `Co-Authored-By` trailer, so AI involvement stays traceable from history.

## Flathub

[Flathub's generative AI policy](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy) (checked 2026-10-31) sets two rules:

- The Flatpak manifest and the Flathub submission (its pull request, commit messages, description, review comments and replies) are human-written. Agents research, explain and debug them, and the human writes them.
- AI-generated code and docs are disclosed at submission. Every agent-written commit carries a `Co-Authored-By` trailer, so the disclosure can be traced from history.

## Versioning

- Before you commit, run `python3 dev/version.py bump minor` for a new feature or a change to what a user keeps, such as the workout file format or the settings file, or `python3 dev/version.py bump patch` for everything else, including docs, tests and CI.
- Every pull request gets exactly one bump, docs-only and CI-only pull requests included, and so does every push straight to main. Bump once per change, not once per commit.
- The CI `version` job fails a pull request whose version is not higher than main's, or whose places disagree. A push to main whose version already has a tag on another commit fails the release job.
- Renovate pull requests are bumped by the maintainer: in the same push that regenerates `cargo-sources.json` when the pull request changes `Cargo.lock`, and in a push of its own when it only changes a workflow file.
- The OpenWiki update workflow bumps its own pull requests (a patch) and puts a `Co-Authored-By` trailer in its commit, so nobody bumps those by hand. A pull request that changes the workflow itself is bumped like any other.

## CodeRabbit

[CodeRabbit](https://www.coderabbit.ai) reviews pull requests, configured in `.coderabbit.yaml`. It only comments and never pushes commits: its autofix, unit test, simplify, CI fix and merge conflict features are off, so the `Co-Authored-By` trailer rule above keeps holding. It skips the Flatpak manifest, which is human-written, and Renovate's pull requests. Treat its comments as suggestions to weigh, not instructions.

## Agent skills

### Issue tracker

Issues live on GitHub, in the repo behind `origin`, accessed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

<!-- OPENWIKI:START -->

## OpenWiki

This repository has a generated `openwiki/` evidence index. It is optional just-in-time context, not required startup reading.

- Do not enumerate, preload, or search wikis at task start. Use retrieval when the user asks for it, when unfamiliar architecture or dependency behavior materially affects the task, or when source inspection leaves an important uncertainty. Stop once the question is grounded.
- When those conditions apply and OpenWiki retrieval tools are available, use `openwiki_search` for just-in-time context and `openwiki_read` for the relevant complete sections. If search returns `workspace_required`, ask which listed workspace to use and retry with its ID.
- Use `openwiki_list_workspaces` or `openwiki_list_wikis` when workspace membership itself needs to be discovered.
- If the retrieval tools are unavailable, read `openwiki/quickstart.md` and follow its links to the relevant pages.
- Treat source code and tests as authoritative. A brief's unknowns and review items are verification gaps, not automatic requirements.
- Prefer the narrowest quiet validation that proves the changed behavior. Preserve complete failure output.

Use the repository's documented maintenance process to refresh generated pages after source changes. Check its configuration and completed runs before relying on automatic updates. Do not hand-edit generated OpenWiki pages unless explicitly asked; prefer updating source code/docs and letting OpenWiki regenerate.

<!-- OPENWIKI:END -->
