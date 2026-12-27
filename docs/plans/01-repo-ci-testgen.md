# 1. Repo, CI and synthetic test data

Status: approved

## Goal

Turn the skeleton into a working repo: it builds, checks itself locally and on GitHub, gives each worktree its own environment, and generates the first two synthetic scenarios.

## In scope

| Area | What | Where |
|---|---|---|
| Rust workspace | All 11 crates and the `redthread` binary compile, with no product logic. Pinned toolchain and versions, `unwrap` denied outside tests, every lint exception needs a reason. | `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `crates/`, `bins/` |
| Dependency direction | A test that `api` and `mcp` never depend on `storage`, `core` does no I/O, and only `analysis` uses DataFusion | `tests/` |
| Front end tooling | The locked set from [frontend.md](../frontend.md#front-end-tooling) that an empty page needs: React with the compiler, TypeScript, Vite, pnpm, Tailwind, Oxlint, Oxfmt, Vitest. Bundle budget check. The other packages arrive with the task that first uses them, at the versions listed there. | `web/` |
| Folder rules | A short `CLAUDE.md` in `crates/core`, `crates/ingest`, `web` and `web/src/board`. The folders exist already, so these are overdue. | those folders |
| Commands | `check`, `merge-check`, `release`, `mutants`, `dev`, `dev-stop`, `dev-list` | `justfile`, `scripts/` |
| Licences and advisories | Allowed licences only, for Rust and npm | `deny.toml`, `web/` |
| Claude Code hooks | After an edit: format and lint changed files, clippy on the changed crate. Before an edit: block expected results, snapshots, lint settings and CI files unless Ahmed allows it. At session start: start the worktree's environment. | `.claude/` |
| Git hooks | Commit: format, lint, clippy on changed crates, secret scan, and the [git rules](../development.md#git). Push: refuse `main`, run `just check`. | `.githooks/` |
| GitHub workflows | `pr`, `daily` and `tag`, as described in [quality.md](../quality.md#quality-gates). A new push cancels the old run, docs-only changes skip it, and changes to protected files are listed on the pull request. | `.github/` |
| Worktrees | Everything in [development.md](../development.md#worktrees): names, ports 7700 to 7799, a database and bucket each, Caddy routes marked by ID, logs in `.dev/`, cleanup | `scripts/`, `.claude/` |
| Shared containers | Pinned Postgres and RustFS for development | `deploy/` |
| `testgen` | Matching JMX, JTL and metrics CSV for the login cascade and the clean run, from a fixed seed. Messy on purpose: variables in labels, long and duplicate names, both transaction controller modes, a Groovy script that sets a variable. Each states its expected incidents and time windows. | `crates/testgen/` |
| Docs | Fix two places that disagree with `quality.md`, see Risks and assumptions. Set task 1's status. | `docs/` |

## Out of scope

Required by the docs, but nothing exists yet for them to run on. Each is added by the task that creates its subject.

| Requirement | Added in |
|---|---|
| Server, three modes, login, `AuthContext`, route test, migrations and their checks, job queue, OpenTelemetry, local Grafana stack, embedded front end, colour and duration tokens, text files | Task 2 |
| Container image, Compose install and smoke test in the tag workflow | Task 2, with the upload step in task 6 |
| Playwright in three browsers, light and dark | Task 2 |
| Storage tests on RustFS and SeaweedFS, multi-replica test | Task 2, extended in 6 and 9 |
| Parser property tests, hostile files, parsing benchmark, 2 GB limit | Task 3 |
| Error burst, pool saturation, general outage, load only and regression scenarios | Task 5 |
| `redthread analyze` and `redthread anonymize` | Task 5 |
| Generated TypeScript types and their check, op log property tests | Task 7 |
| WASM build, 200-card board and idle tests, forty-incident run | Task 8 |
| Leak, publish and obliterate tests | Task 9 |
| Shipped skills and their tests | Task 11 |
| Struggling injector scenario | Task 14 |
| Choice of licence for Redthread | Task 23 |

## Acceptance criteria

- [ ] On a fresh clone with the tools installed, `just check` passes.
- [ ] Every crate in [the layout](../architecture.md#workspace-layout) builds, and a forbidden dependency makes the test fail.
- [ ] An `unwrap` outside tests, a lint exception without a reason, a banned licence and a bundle over budget each fail `just check`.
- [ ] A commit with a fake secret, or a message mentioning Claude or Anthropic, is refused.
- [ ] A push to `main` is refused locally.
- [ ] Claude Code can't edit a protected file without Ahmed's permission.
- [ ] The `pr` workflow is green on this task's pull request, in about 5 minutes with a warm cache.
- [ ] `just merge-check` posts its result on the pull request, tied to the commit.
- [ ] The `tag` workflow refuses a tag without the release results.
- [ ] Two worktrees started at the same moment get different ports, databases, buckets and addresses, and both answer through Caddy with hot reload working.
- [ ] Starting a worktree leaves every other Caddy route unchanged. Removing it leaves no server, route, database or bucket behind.
- [ ] With Caddy stopped, or a name already taken, starting fails with a clear message and leaves nothing running.
- [ ] The same seed gives byte-identical files, and Ahmed has reviewed both scenarios' expected results.
- [ ] No file in the repo comes from `local-data/`.

## Tests

| Test | What it proves |
|---|---|
| Dependency direction | Permissions can't be bypassed by calling `storage` |
| `testgen` determinism | Same seed, same bytes |
| `testgen` consistency | Every JTL label comes from an element in the JMX, and times are in order within a thread |
| Login cascade | Requests using the token return 401 only after a failed login in the same thread and iteration |
| Clean run | No failed samples, and stable response times |
| Hook tests | Each hook refuses what it should and allows normal work |
| Worktree tests | Naming, simultaneous starts, failure cases and cleanup |
| Front end smoke test | The empty page renders under Vitest |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates), limited to what exists after this task.

## Steps

1. Push the initial commit, then create the task 1 worktree.
2. Install the missing tools listed below.
3. Rust workspace, lints, licences and the dependency test.
4. Front end tooling and an empty page.
5. `justfile` and git hooks.
6. Folder `CLAUDE.md` files and Claude Code hooks.
7. Shared containers and worktree commands.
8. `testgen` with the clean run, then the login cascade. Stop for Ahmed to review the expected results.
9. GitHub workflows, then the pull request.
10. Fill in the evidence below.

## Risks and assumptions

**This machine, checked on 2026-12-27**

- Rust, cargo-nextest, cargo-deny, cargo-mutants and gitleaks are not installed. Approving this plan approves installing them, plus the official rust-analyzer plugin for Claude Code.
- pnpm is 11.18 and the docs lock version 12. It is pinned in `web/package.json`, leaving the global version alone.
- Docker and Caddy are installed but not running. Ahmed starts Docker. Caddy is started on port 8888 only if it is still free.

**Choices made**

- Plain scripts in `.githooks/`, so no hook manager is added.
- There is no server until task 2, so until then the API side of a worktree is a small stand-in used only by the development scripts. No route is added to the product.
- Checks that have no subject yet are left out of the recipes, never shown as passed.
- If GitHub doesn't offer branch protection for this private repo, the push hook does the job, as `quality.md` allows.

**Docs that disagree**

`quality.md` owns the gates, so the other two are corrected to match it:

- `architecture.md` says CI runs the storage tests. They are in the local heavy set.
- `frontend.md` says CI fails above the bundle budget. It is in the local fast set.

## Evidence

Filled in at the end: how each acceptance criterion was shown to be true.

## Noticed, not done
