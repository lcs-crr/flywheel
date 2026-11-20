# Issue tracker: Forgejo

Issues and specs for this repo live as issues on the self-hosted Forgejo repo behind the `origin` remote. Call the Forgejo REST API with curl, following the `forgejo-api` skill (`~/.agents/skills/forgejo-api/SKILL.md`). Don't use the `fj` or `tea` CLIs, and never print the token.

## Setup for every command

Shell state doesn't persist between calls, so start each command with:

```bash
REMOTE=$(git remote get-url origin)   # https://<host>/<owner>/<repo>.git, ssh://git@<host>/<owner>/<repo>.git or git@<host>:<owner>/<repo>.git
HOST=$(sed -E 's#^(https?://|ssh://)?([^@/]+@)?([^/:]+)[:/].*#\3#' <<<"$REMOTE")
SLUG=$(sed -E 's#^(https?://|ssh://)?([^@/]+@)?[^/:]+[:/]##; s#\.git$##' <<<"$REMOTE")
OWNER=${SLUG%%/*} REPO=${SLUG#*/}
API=https://$HOST/api/v1
TK="Authorization: token $(cat ~/.config/forgejo-api/token)"
R=$API/repos/$SLUG
```

Writes need the token's `write:issue` scope. A 403 names the missing scope: report it to the user instead of retrying. Add `-w '\n%{http_code}\n'` to every write and check the status: 201 for creates, 200 for edits, 204 for deletes.

## Conventions

- **Create an issue**: put a multi-line body in `$BODY` with a heredoc, then `jq -n --arg t "..." --arg b "$BODY" '{title: $t, body: $b}' | curl -sS -X POST -H "$TK" -H 'Content-Type: application/json' --data-binary @- "$R/issues"`. Passing the body through `jq` keeps the quoting intact. The create call's `labels` field only accepts label **IDs**, so apply labels by name afterwards (see **Apply / remove labels**).
- **Read an issue**: `curl -sS -H "$TK" "$R/issues/<n>" | jq '{number, title, body, state, labels: [.labels[].name], assignees: [.assignees[]?.login]}'`, then the comments with `curl -sS -H "$TK" "$R/issues/<n>/comments" | jq '[.[] | {user: .user.login, body}]'`.
- **List issues**: `curl -sS -H "$TK" "$R/issues?type=issues&state=open&limit=50&labels=<a>,<b>"`. Always pass `type=issues`, because without it the endpoint also returns pull requests. `labels` matches issues that have **any** of the listed labels. Fetch `page=2`, `page=3` and so on until you get an empty array.
- **Sub-issues**: Forgejo has none. Put `Part of #<parent>` at the top of the child body, and add the child to a task list (`- [ ] #<child>`) in the parent body.
- **Blocking**: use Forgejo's native issue dependencies. To record that `<child>` is blocked by `<blocker>`, run `curl -sS -X POST -H "$TK" -H 'Content-Type: application/json' -d "{\"owner\":\"$OWNER\",\"repo\":\"$REPO\",\"index\":<blocker>}" "$R/issues/<child>/dependencies"`. To remove the link, send the same body with `-X DELETE`. A ticket is unblocked once every blocker is closed.
- **Count open blockers**: `curl -sS -H "$TK" "$R/issues/<n>/dependencies" | jq '[.[] | select(.state == "open")] | length'`. Zero means the ticket can start.
- **Comment on an issue**: `jq -n --arg b "$BODY" '{body: $b}' | curl -sS -X POST -H "$TK" -H 'Content-Type: application/json' --data-binary @- "$R/issues/<n>/comments"`.
- **Apply / remove labels**: to add, run `curl -sS -X POST -H "$TK" -H 'Content-Type: application/json' -d '{"labels":["ready-for-agent"]}' "$R/issues/<n>/labels"`, which adds by name. To remove, run `curl -sS -X DELETE -H "$TK" "$R/issues/<n>/labels/<name-or-id>"`. A label has to exist in the repo before you can apply it. Create a missing one with `curl -sS -X POST -H "$TK" -H 'Content-Type: application/json' -d '{"name":"...","color":"#rrggbb","description":"..."}' "$R/labels"`.
- **Assign**: `curl -sS -X PATCH -H "$TK" -H 'Content-Type: application/json' -d "{\"assignees\":[\"$OWNER\"]}" "$R/issues/<n>"`.
- **Close**: post the explanation as a comment first, then run `curl -sS -X PATCH -H "$TK" -H 'Content-Type: application/json' -d '{"state":"closed"}' "$R/issues/<n>"`.

File issues only into this repo (`$R`).

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

When set to `yes`, PRs go through the same labels and states as issues:

- **Read a PR**: `curl -sS -H "$TK" "$R/pulls/<n>"`. Get the comments from `$R/issues/<n>/comments`, since PRs share the issue comment endpoint, and the diff from `curl -sS -H "$TK" "$R/pulls/<n>.diff"`.
- **List external PRs for triage**: `curl -sS -H "$TK" "$R/pulls?state=open&limit=50" | jq --arg me "$OWNER" '[.[] | select(.user.login != $me) | {number, title, author: .user.login, labels: [.labels[].name]}]'`.
- **Comment / label / close**: use the issue comment and label endpoints with the PR number. To close, run `PATCH "$R/pulls/<n>"` with `{"state":"closed"}`.

Forgejo uses one number space for issues and PRs, so a bare `#42` could be either. Check with `curl -sS -H "$TK" "$R/issues/42" | jq .pull_request`: a non-null value means it's a PR.

## When a skill says "publish to the issue tracker"

Create a Forgejo issue in this repo (`$R`).

## When a skill says "fetch the relevant ticket"

Read it as in **Read an issue** above.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue, and its **child** issues are the tickets. Create the `wayfinder:*` labels on first use (see **Apply / remove labels**).

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body.
- **Child ticket**: an issue whose body starts with `Part of #<map>`, listed in a task list in the map body. Labels: `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once a ticket is claimed, it's assigned to the dev driving it.
- **Blocking**: see **Blocking** under Conventions.
- **Frontier query**: take the open children in the map's task list. Drop any that has an open blocker (see **Count open blockers**) or an assignee. The first one left, in map order, wins.
- **Claim**: assign the ticket to `$OWNER` (see **Assign**), and make that the session's first write.
- **Resolve**: comment the answer, close the ticket, then append a context pointer (gist + link) to the map's Decisions-so-far by editing the map body (`PATCH "$R/issues/<map>"` with `{"body": ...}`).
