# Issue tracker: GitHub

Issues and specs for this repo live as GitHub issues in the repo behind the `origin` remote. Use the `gh` CLI for all operations, and never print the token. Inside a clone `gh` infers the repo from the remote, and `gh api` fills `{owner}` and `{repo}` in a path the same way.

## Setup

- **Version:** the sub-issue and blocking flags below need `gh` 2.94 or later. Check with `gh --version`.
- **Scopes:** the token needs `repo` for issues, labels and pull requests. Merging a pull request that changes `.github/workflows/` also needs `workflow`. A 403 or a missing-scope error names the scope: report it to the user instead of retrying.
- **Target:** file issues only into this repo. In a fork `gh` can default to the upstream parent, so before the first write of a session check the target with `gh repo view --json nameWithOwner`.

## Conventions

- **Create an issue**: put the body in a heredoc and run `gh issue create --title "..." --label "<name>" --body-file - <<'EOF'`. Labels are applied by name, and `--label` can be repeated. A label has to exist before you apply it (see **Apply / remove labels**).
- **Read an issue**: `gh issue view <number> --json number,title,body,state,labels,assignees,comments`.
- **List issues**: `gh issue list --state open --limit 200 --json number,title,labels --jq '[.[] | {number, title, labels: [.labels[].name]}]'`. The default limit is 30, so always pass `--limit`, and use `gh api --paginate` for more than the limit. Repeated `--label` flags, and a comma-separated list, match issues that have **all** the labels, so to find issues with any of several labels run one list per label. `gh issue list` returns only issues, but the raw `gh api repos/{owner}/{repo}/issues` also returns pull requests: filter it with `select(.pull_request | not)`. The list lags a little after a create or an edit, so read a ticket you just touched by number with **Read an issue**.
- **Sub-issues**: GitHub's native sub-issues. Create a child with `gh issue create --parent <parent> ...`, or attach existing issues with `gh issue edit <parent> --add-sub-issue <child>,<child>`, and detach with `--remove-sub-issue`. List a parent's children with `gh api repos/{owner}/{repo}/issues/<parent>/sub_issues --jq '[.[] | {number, title, state, assignees: [.assignees[].login]}]'`.
- **Blocking**: GitHub's native issue dependencies. To record that `<child>` is blocked by `<blocker>`, run `gh issue edit <child> --add-blocked-by <blocker>`, or pass `--blocked-by <number>,<number>` to `gh issue create`. Remove the link with `gh issue edit <child> --remove-blocked-by <blocker>`. List the blockers, closed ones included, with `gh issue view <child> --json blockedBy --jq '[.blockedBy.nodes[] | {number, state}]'`. A ticket is unblocked once every blocker is closed.
- **Count open blockers**: `gh api repos/{owner}/{repo}/issues/<number> --jq .issue_dependencies_summary.blocked_by`. It counts open blockers only (`total_blocked_by` also counts closed ones), and zero means the ticket can start.
- **Comment on an issue**: `gh issue comment <number> --body-file - <<'EOF'`.
- **Apply / remove labels**: `gh issue edit <number> --add-label "<name>"` and `--remove-label "<name>"`. Create a missing label first with `gh label create "<name>" --color <rrggbb> --description "..."`.
- **Assign**: `gh issue edit <number> --add-assignee @me`, and `--remove-assignee <login>` to undo it.
- **Close**: post the explanation with `gh issue comment`, then run `gh issue close <number>` (add `--reason "not planned"` for a ticket that won't be done). On an already-closed issue `gh issue close --comment` drops the comment and still exits 0.
- **Refer to a ticket from a commit or pull request** as `For #<number>`, never with a closing keyword such as `Closes #<number>`: a keyword closes the ticket when the pull request merges, before its completion comment exists.
- **Cite the commit after the merge**: changes land through a pull request with a rebase-merge, which gives the commits new IDs on `main`. A completion comment names the ID that `git fetch` and `git log origin/main` show after the merge, not the ID from the branch.
- **Renovate's dashboard**: the issue titled "Dependency Dashboard" belongs to Renovate. Do not triage, edit, comment on or close it.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

When set to `yes`, PRs go through the same labels and states as issues, using the `gh pr` equivalents:

- **Read a PR**: `gh pr view <number>`, then `gh pr view <number> --comments` (off a terminal, `--comments` prints only the comments, not the body), and `gh pr diff <number>` for the diff.
- **List external PRs for triage**: `gh api --paginate 'repos/{owner}/{repo}/pulls?state=open' --jq '.[] | select(.author_association | IN("OWNER","MEMBER","COLLABORATOR") | not) | {number, title, author: .user.login, author_association, labels: [.labels[].name]}'`.
- **Comment / label / close**: `gh pr comment`, `gh pr edit --add-label` and `--remove-label`, and `gh pr close`.

GitHub shares one number space across issues and PRs, so a bare `#42` could be either. Resolve it with `gh pr view 42` and fall back to `gh issue view 42`, or read `gh api repos/{owner}/{repo}/issues/42 --jq .pull_request`: a non-null value means it's a PR.

## When a skill says "publish to the issue tracker"

Create a GitHub issue in this repo (see **Create an issue**).

## When a skill says "fetch the relevant ticket"

Read it as in **Read an issue** above.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue, and its **child** issues are the tickets. Create the `wayfinder:*` labels on first use (see **Apply / remove labels**).

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body.
- **Child ticket**: a sub-issue of the map (see **Sub-issues**). Labels: `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once a ticket is claimed, it's assigned to the dev driving it.
- **Blocking**: see **Blocking** under Conventions.
- **Frontier query**: list the map's sub-issues (see **Sub-issues**), in the order the map keeps them, and keep the ones whose `state` is `open`. Drop any that has an open blocker (see **Count open blockers**) or an assignee. The first one left wins.
- **Claim**: assign the ticket to the dev (see **Assign**), and make that the session's first write.
- **Resolve**: comment the answer, close the ticket, then append a context pointer (gist + link) to the map's Decisions-so-far by editing the map body (`gh issue edit <map> --body-file -`).
