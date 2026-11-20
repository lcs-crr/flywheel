# Flywheel

A GTK4 app for GNOME, written in Rust, that sets a target power on a Bluetooth bike trainer.

## Public repository

Everything committed or filed here is public. Write placeholders for anything personal, and use synthetic or anonymised data in test fixtures (no real names, emails, user IDs, hostnames, IP addresses, tokens, or Bluetooth device addresses and serial numbers). Real hosts and credentials stay in the local environment: the git remote, `~/.config`.

Every agent-written commit carries a `Co-Authored-By` trailer, so AI involvement stays traceable from history.

## Agent skills

### Issue tracker

Issues live on the self-hosted Forgejo repo behind `origin`, accessed through the REST API (`forgejo-api` skill). See `docs/agents/issue-tracker.md`.

### Triage labels

Default vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
