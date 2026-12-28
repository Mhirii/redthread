# Redthread

A detective board for performance test results. Rust backend, React front end.

## Before anything else

1. Read [docs/decisions.md](docs/decisions.md). Don't bring back something already rejected.
2. **Write a plan and wait for approval before touching code.** Goal, scope, out of scope, acceptance criteria, tests, checks. See [docs/development.md](docs/development.md#plan-before-code).
3. **Stay inside the plan.** If something outside it is needed, stop and ask. List other things you notice; don't do them.
4. A question or a discussion is not a request to build.

## Where to look

Read only what the job needs.

| Topic | File |
|---|---|
| What it is, principles, v0 scope | [product.md](docs/product.md) |
| Campaigns, nodes, links, visibility, undo, deletion, schema | [domain.md](docs/domain.md) |
| Understanding the JMX, cascades, asking the user | [script-model.md](docs/script-model.md) |
| Ingest, SLAs, phases, detection, reconcile | [pipeline.md](docs/pipeline.md) |
| Stack, access, storage, scaling, observability, repo layout | [architecture.md](docs/architecture.md) |
| MCP tools and shipped skills | [mcp.md](docs/mcp.md) |
| Theme, motion, board, front end tooling | [frontend.md](docs/frontend.md) |
| How each screen looks and behaves | [design/](design/HANDOFF.md) |
| Report | [report.md](docs/report.md) |
| Tests, gates, real data | [quality.md](docs/quality.md) |
| Plans, worktrees, how we work | [development.md](docs/development.md) |
| What to build, in which order | [tasks.md](docs/tasks.md) |

Each fact lives in one file. If code changes something documented, change the document in the same pull request.

## Rules

**Security and data**

- Every service function takes an `AuthContext`, except login, refresh, background jobs and server commands. Never add a public route without asking.
- `api` and `mcp` call `service`, never `storage`. Every read goes through `visible_to`.
- Only synthetic data in the repo. The real files in `local-data/` may be read and used in a local Redthread, but never changed or deleted, and nothing from them goes into the repo, commits or pull requests.
- Logs, metrics and traces hold IDs, never content. Every new route, job and MCP tool has a span and metrics.

**Code**

- No `unwrap` outside tests.
- Typed timestamps and durations, never bare numbers.
- No state in memory or on local disk that another replica would need.
- No colours, sizes, corners, shadows, durations or fonts outside the token files. No user-facing text outside the text files.
- Front end state follows [Where state lives](docs/frontend.md#front-end-tooling). Don't add front end libraries without asking.
- No dependency, font or image without a licence from the allowed list.
- Read the current docs before using DataFusion, `rmcp`, `graphile_worker`, React Flow or PixiJS.

**Git**

- Short, direct commit titles, with no description unless it's needed. No Claude or Anthropic signature, co-author or mention in commits, branches, tags or pull requests. See [Git](docs/development.md#git).

**Checks**

- Never change expected results, snapshots, lint settings or CI files to make a check pass. Never use `--no-verify`.
- If a check fails, fix the code, or stop and say so.

Folders with rules of their own (`crates/core`, `crates/ingest`, `web`, `web/src/board`) get a short `CLAUDE.md` when they are created.
