# Flywheel

A GTK4/libadwaita app for GNOME, written in Rust, that composes FTP-relative bike workouts and rides them on a Bluetooth bike trainer.

## Public repository

Everything committed or filed here is public. Write placeholders for anything personal, and use synthetic or anonymised data in test fixtures (no real names, emails, user IDs, hostnames, IP addresses, tokens, or Bluetooth device addresses and serial numbers). Real hosts and credentials stay in the local environment: the git remote, `~/.config`.

Every agent-written commit carries a `Co-Authored-By` trailer, so AI involvement stays traceable from history.

## Flathub

[Flathub's generative AI policy](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy) (checked 2026-10-31) sets two rules:

- The Flatpak manifest and the Flathub submission (its pull request, commit messages, description, review comments and replies) are human-written. Agents research, explain and debug them, and the human writes them.
- AI-generated code and docs are disclosed at submission. Every agent-written commit carries a `Co-Authored-By` trailer, so the disclosure can be traced from history.

## Agent skills

### Issue tracker

Issues live on the self-hosted Forgejo repo behind `origin`, accessed through the REST API (`forgejo-api` skill). See `docs/agents/issue-tracker.md`.

### Triage labels

Default vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
