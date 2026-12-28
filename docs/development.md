# Development

How the work is done: plan before code, worktrees, Claude Code.

## Plan before code

Before touching any code, Claude Code writes a work plan and waits for Ahmed's approval. This applies to everything, a one-line fix included. A small job gets a small plan.

The plan is a file in `docs/plans/`, made from [the template](plans/_template.md), and is committed with the work. It has:

- **Goal:** one or two sentences
- **In scope:** exactly what will change, with the files or folders it may touch
- **Out of scope:** what a reader might expect but won't be done
- **Acceptance criteria:** things that can be checked, each true or false
- **Tests:** which ones are added or changed, and what each proves
- **Checks:** which gates must pass
- **Steps:** in order, small enough to review
- **Risks and assumptions**

**Staying inside it**

- Do what the plan says and nothing else. No extra features, refactoring, dependencies or files, however useful they look.
- Being asked a question, or to discuss or write down an idea, is not a request to build it.
- If the work turns out to need something outside the scope, stop, explain why, and ask. Continue only once the plan is changed and approved.
- Anything noticed on the way goes under "Noticed, not done" at the end of the plan.
- The work is done when every acceptance criterion is shown to be true, with the evidence. "Should work" doesn't count.
- The reviewing session rejects any change the plan doesn't cover, even a good one.

## Worktrees

Each git worktree gets its own running copy of Redthread at `http://<name>.localhost:8888`. One Caddy, already running on port 8888, routes to all of them. Caddy is only for development; the product still ships as one binary.

**When a worktree is created**

1. Take its name from the folder, reduced to lowercase letters, digits and dashes. `Feat board_threads` becomes `feat-board-threads`. The main checkout is `redthread`.
2. Pick unused ports between 7700 and 7799, one for the API and one for the front end. Keep the same ones on the next start when they are still free.
3. Give it its own Postgres database and S3 bucket, on the shared development containers. Two worktrees must never share data, because their migrations can differ.
4. Build the server, add a test user (in `.dev/env`), and start both servers in the background, with logs in `.dev/` inside the worktree. After a Rust change, run `just dev-stop` and `just dev` again. The threads are Rust too, built for WASM when the front end needs them. Rustup gets that target by itself, from `rust-toolchain.toml`.
5. Register the address with Caddy through its admin API: `/api` and `/mcp` go to the API, everything else to the front end.
6. Tell the user: "This worktree is at http://feat-board-threads.localhost:8888". Claude Code says it in its first reply, and uses that address in its own tests.

**Rules**

- This happens by itself when a Claude Code session starts in a worktree, through a hook. The same commands work by hand: `just dev`, `just dev-stop`, `just dev-list`.
- Only add or remove our own Caddy routes, marked with an ID per worktree. Never replace the Caddy config, since other projects may use it.
- If a name is already taken in Caddy, stop and say so.
- If Caddy isn't running, say so clearly and don't start half an environment.
- Two worktrees starting at once must not pick the same port.
- Hot reload and live updates must work through Caddy.
- Delete `target/` after each merged pull request, once nothing in that worktree is building. It keeps growing otherwise, and the next build makes it again.
- When a worktree is removed, stop its servers, remove its route, and drop its database and bucket. The next start also cleans up after worktrees deleted by hand.
- Caddy forgets routes added this way when it restarts without its saved config, so starting again registers them again.

## Dashboard

`just grafana` starts one local Grafana for all worktrees and prints its address. A running environment keeps its settings, so run `just dev-stop` and `just dev` after it. From then on, that worktree sends its logs, metrics and traces there. New numbers take up to a minute to show.

- The dashboard has a choice of worktree. A log line leads to its trace: open it and follow `trace_id`.
- `just grafana-stop` stops it, and everything it held is gone. Restart the environments after it too, or they keep trying to send.

## Git

- **Commit titles** are short and direct. Add a description only when the title isn't enough, and keep it very short.
- **Pull request descriptions** are the only place for detail: bullet points, direct and clear.
- **No AI attribution anywhere in git:** no signature, no co-author line, and no mention of Claude or Anthropic in commits, branch names, tags or pull requests.

## Working with Claude Code

- **Big chunks** for login, parsers, ops and the API: Claude Code runs long, tests judge it, Ahmed reviews the result.
- **Short steps** for the board and detection quality, with Ahmed watching.
- Task 1 sets up the checks, hooks and worktrees described here and in [quality.md](quality.md).
- At most two sessions in parallel, in separate git worktrees, once the shared types are stable.
- A fresh session with no shared context reviews each diff against its work plan and these docs.
- Use Redthread to build Redthread: as soon as MCP works, let Claude Code investigate a synthetic run through it. Every place it gets stuck is a missing tool or a bad description.
- Keep `docs/decisions.md`, one line per decision and why, so a new session doesn't bring back something already rejected.

## Development skills

None at the start. Do a task once by hand, and make it a skill when it repeats. Likely ones: add a parser, add a detector, add an MCP tool.
