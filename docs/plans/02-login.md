# 2. Login, sessions page, workspaces and permission checks

Status: approved

## Goal

A running server where people log in, see and revoke their sessions, and can only reach their own workspaces. Every later feature goes through these checks.

## Decisions for Ahmed

1. **The [public routes](#public-routes).**
2. **People are managed by commands on the server, not in the app.** `redthread user add` and similar. This needs no extra page, no extra routes and no second kind of admin. The catch: adding a colleague takes access to the server. A page can come with role management in task 22.
3. **`just check`, and so every push, will need Docker running.** Login is tested on a real Postgres.

## In scope

| Area | What | Where |
|---|---|---|
| Binary | `server`, `worker` and `all` modes, config from environment variables, clean shutdown | `bins/redthread` |
| Commands | `workspace create`, `user add`, `user set-role`, `user reset-password` | `bins/redthread` |
| Database | Migrations. Tables: users, sessions, login attempts, workspaces, roles. | `crates/storage` |
| Login | Passwords, access and refresh tokens, cookies, CSRF protection, rate limits, `AuthContext` | `crates/service`, `crates/api` |
| Sessions | List, revoke one, revoke all others, change password, hourly cleanup job | `crates/service`, `crates/api` |
| Workspaces | View, edit and admin roles, stored and checked in the service layer | `crates/service`, `crates/api` |
| Job queue | `graphile_worker` behind our own small interface, with worker recovery on | `crates/storage` |
| Observability | JSON logs, and a span and metrics per route and job. Sent over OTLP, off until configured. | `crates/`, `bins/` |
| Front end | Login and sessions pages, colour tokens for light and dark, duration tokens, one text file, a strict content security policy, embedded in the binary as described in [architecture.md](../architecture.md#front-end-delivery) | `web/`, `crates/api` |
| Types | API types generated from Rust with `ts-rs`. The task 1 plan had this in task 7, but these pages already need it. | `crates/`, `web/src/generated/` |
| Checks | The tests below, and a new `postgres` check, also added to the list in `.github/workflows/pr.yml` | `scripts/check.mjs`, `tests/`, `web/`, `.github/` |
| Worktrees | The real server replaces task 1's [stand-in](#replacing-the-stand-in), with a test user | `scripts/dev/` |
| Docs | The [fixes below](#docs-to-fix), new lines in `decisions.md`, task status | `docs/` |

### Public routes

| Route | Why it is public |
|---|---|
| `POST /api/auth/login` | Nobody is logged in yet |
| `POST /api/auth/refresh` | The access token has expired by then. It needs a valid refresh cookie. |
| `GET /healthz`, `GET /readyz` | Liveness and readiness. They return a status and nothing else. |
| `GET /`, `/assets/*`, and unknown paths outside `/api` and `/mcp` | The front end's own files. No data. |

### Closed routes

- **Your own account:** `POST /api/auth/logout`, `GET /api/me`, `PUT /api/me/password`, `GET /api/sessions`, `POST /api/sessions/{id}/revoke`, `POST /api/sessions/revoke-others`
- **Your workspaces:** `GET /api/workspaces`, `GET /api/workspaces/{id}`

### How login works

- **Access token:** a JWT valid for 10 minutes, holding only the user and session IDs. Roles are read from Postgres on each request.
- **Refresh token:** the session ID plus a random secret, stored hashed in the session's row. It expires after 30 days without use.
- **Stolen tokens:** each refresh replaces the secret. The previous one still works for 10 seconds, for two tabs refreshing at once. Anything older revokes the session.
- **Cookies:** `HttpOnly` and `SameSite=Strict`, and `Secure` when the public address is HTTPS.
- **CSRF:** a request that changes something must come from our own address.
- **Rate limits:** in 15 minutes, 5 failed logins per email and address together, and 30 per address.
- **Passwords:** Argon2id, at least 12 characters, no other rules.

### Replacing the stand-in

The development scripts and their test rely on `/api/health` returning the worktree's name. The product gets no such route, and Caddy's routes don't change.

- **Start:** `just dev` builds the binary, copies it into the worktree's `.dev/` and runs it from there. After a Rust change, restart it by hand.
- **Is it up?** `/readyz`, asked directly on the API port. Through Caddy, `GET /api/me` must answer 401. `/healthz` is no use there: it reaches Vite, which answers 200 with the page.
- **Is it the right one?** The scripts already check that the process is theirs and that the Caddy route has its port. The test also logs in: each worktree's test user works at its own address and is refused at the other.
- **Other checks in that test:** `/mcp` must answer our 404 and not the page. The live events check gets a small event server inside the test, until task 9 brings the real one. None is dropped.

## Out of scope

Rows marked * were in the first draft, or given to task 2 by the docs or the task 1 plan. They move to the task that first needs them.

| Requirement | Done in |
|---|---|
| Container image, production Compose, licences file, smoke test * | Task 6, when there is something to install |
| S3 client and its storage tests * | Task 6, the first to store a file |
| Full multi-replica test, a trace that follows a job through the queue * | Task 6, the first request that queues a job |
| Local Grafana stack and dashboard * | Task 6, when there is parsing to look at |
| Check that migrations apply to the previous version * | Task 6, the first with a previous version |
| Projects, campaigns and runs, and roles on a project * | Task 6 |
| MCP tokens on the sessions page, and telling people from agents * | Task 11, when something accepts them |
| Page to manage people * | Task 22 |
| Final look, animations beyond what the two pages need, theme switch, Plain tone, operator's text file, About page, automated contrast check | Task 8 |
| `visible_to`, leak and publish tests, live updates | Task 9 |
| SSO | Task 24 |
| Password reset by email, two-factor login | After v0, no task yet |

## Acceptance criteria

- [x] On an empty database, the commands create a workspace and an admin, who can then log in in the browser. There is no sign-up.
- [x] Every closed route answers 401 without a token.
- [x] A user from another workspace gets the same 404 for a real ID as for one that never existed.
- [x] Only the auth layer can create an `AuthContext`.
- [x] An unknown email and a wrong password get the same answer.
- [x] The sixth failed login within 15 minutes is refused, even when spread over two servers.
- [x] A request that changes something is refused when it comes from another site.
- [x] The sessions page shows label, type, creation and last use, and marks the current session.
- [x] A revoked session can't refresh, and its access token stops working within 10 minutes.
- [x] Changing or resetting a password revokes all other sessions.
- [x] Two tabs refreshing at once stay logged in. Reusing an older refresh token revokes the session.
- [x] The cleanup job deletes sessions that ended more than 90 days ago, a period set in config, and keeps the rest.
- [x] A job whose worker is killed is finished by another worker.
- [x] `just dev` starts the real server in a worktree, its test user can log in there, and the stand-in is gone.
- [x] All three modes start, answer the health routes and stop cleanly.
- [x] No email, password or token appears in a log, metric or trace, and nothing is sent until OTLP is configured.
- [x] Both pages work in Chromium, Firefox and WebKit, in light and dark.
- [x] The binary serves the front end with the caching and 404 rules from `architecture.md`, and the first load stays within 150 kB.
- [x] The pages the binary serves carry a content security policy that blocks inline scripts and other sites' scripts, and both pages work under it in all three browsers.
- [x] No colour or duration is written outside the theme files.

## Tests

| Test | What it proves |
|---|---|
| **Every route** | One table in the code builds the router and feeds this test. It calls each route without a token, then as a user from another workspace. A new route can't be added without being tested. |
| Public routes | They are exactly the ones above |
| Login and tokens | Same answer for wrong email and password, rate limit, refresh, overlap, reuse, expiry |
| Sessions | Labels, revoking, password change, and one user can't see another's |
| Roles | View, edit and admin each allow what they should and nothing more |
| Two servers | Both start at once on an empty database. Log in on one, refresh on the other, share the rate limit. |
| Jobs | Cleanup deletes the right rows and can run twice. A killed worker's job is recovered. |
| Secrets in telemetry | Marked emails, passwords and tokens appear nowhere |
| Front end delivery | Caching, compression, 404 rules, one reload when a file is missing. Uses small sample files, so it needs no front end build. |
| Generated types | A Rust test fails when the committed TypeScript differs, so it runs on pull requests too |
| Content security policy | In the three browsers, on the built front end: an injected script doesn't run, and the pages raise no violation |
| Playwright | Log in, fail to log in, revoke, log out everywhere else, change password |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates), limited to what exists after this task.

- **Postgres:** the new `postgres` check runs before the Rust tests and starts the development container from `deploy/dev/compose.yaml`. Each test gets its own throwaway database.
- **Without Docker**, it fails with "Docker isn't running", the Rust tests are skipped, and the push is refused.
- **On GitHub**, `pr.yml` runs the same check.
- **Playwright** is the only other new check. It joins the heavy set.

## Steps

Two pull requests.

| # | Step | Who |
|---|---|---|
| | **A: server** | |
| 1 | Dependencies, `postgres` check, config, modes, health routes, migrations, logs and metrics | Main session |
| 2 | Route table, `AuthContext` and the every-route test, before any real route | Main session |
| 3 | Commands, login, tokens, rate limits | Main session |
| 4 | Sessions, password change, workspaces and roles | Main session |
| 5 | Job queue and cleanup | Main session |
| 6 | Replace the stand-in | Main session |
| 7 | Review by a fresh session | Opus medium |
| | **B: front end** | |
| 8 | Types, colour and duration tokens, text file, login and sessions pages. **Stop for Ahmed to look at them.** | Sonnet medium sub-session |
| 9 | Embedding, delivery rules, content security policy, Playwright | Same sub-session |
| 10 | Docs, evidence, review by a fresh session | Main session, then Opus medium |

## Risks and assumptions

### What task 1 delivered

Read in the code at `0d6ddee`; the checks were not run again. Everything this plan relies on is there: empty crates and binary, the rule that keeps `api` away from `storage`, a database and Caddy route per worktree, and a tested empty page. Only the stand-in takes more work than expected.

### New dependencies

Versions and licences read from crates.io and npm on 2026-12-27. `clap`, `serde`, `thiserror` and `jiff` are already in the repo. Approving this plan approves them, plus Playwright's three browsers.

| For | Package | Licence |
|---|---|---|
| HTTP | axum 0.8, axum-extra 0.12, tower-http 0.7, tokio 1.55 | MIT |
| Postgres and jobs | sqlx 0.9, graphile_worker 0.15 | MIT or Apache-2.0; MIT |
| Tokens | jsonwebtoken 12 on aws-lc-rs 1.20, sha2 0.11, rand 0.10 | MIT; ISC and (Apache-2.0 or ISC); MIT or Apache-2.0 |
| Passwords | argon2 0.6 | MIT or Apache-2.0 |
| Telemetry | tracing 0.1, tracing-subscriber 0.3, tracing-opentelemetry 0.34 | MIT |
| Telemetry export | opentelemetry 0.33 with its SDK, OTLP exporter and tracing appender | Apache-2.0 |
| Embedding, types | rust-embed 8.14, ts-rs 12 | MIT |
| IDs | uuid 1 | MIT or Apache-2.0 |
| Times in Postgres | jiff-sqlx 1.0 | MIT or Unlicense |
| Front end, already locked | TanStack Router and Query, Base UI | MIT |
| Tests | Playwright 1.66 | Apache-2.0 |

- TanStack Router depends on `isbot`, under the Unlicense. Ahmed approved adding that licence to the npm list on 2026-12-27. The Rust list already had it, and `isbot` doesn't end up in the files we ship.
- Worker recovery is off by default in `graphile_worker`, so we turn it on.
- The default TLS option of sqlx and `graphile_worker` brings in `webpki-roots`, whose licence isn't on our list. We use the system's certificates.

### Choices made

- **HTTPS** is handled by the operator's own proxy, whose address goes in config so that rate limits see the real client. Plain HTTP works only on `localhost` and `*.localhost`, unless a setting allows it.
- **Development** runs on plain HTTP without that setting. WebKit drops `Secure` cookies there, so they aren't marked. Tried on this Mac in Chromium and WebKit; Playwright will be the first check in Firefox.
- **Time:** `jiff` everywhere, and `chrono` is never added. `testgen` already uses `jiff`, and it works with sqlx and `ts-rs`. `graphile_worker` uses `time` internally, which stays behind our queue interface.
- **Browser labels** come from a small function of our own. The usual crates haven't been updated in over two years.
- **Last use** of a session is its last refresh, so it can be 10 minutes behind.
- **Losing the connection during a refresh** can log that browser out. This is the price of detecting stolen tokens.
- **Knowing a session ID** is enough to end that session, because a wrong secret is treated as an old one. IDs are in the logs, so whoever reads those can log people out, but never in.
- **Secret settings** (`DATABASE_URL`, `JWT_KEY`) have no command-line flag, because other users of the machine can see those.
- **Command output** is plain text in the code, not in the text file, because only the operator sees it.
- **The two pages** are plain and functional with neutral tokens, because the design is being redone.

### Docs to fix

| Where | Problem | Fix |
|---|---|---|
| `CLAUDE.md`, `architecture.md` | Login, refresh, jobs and commands have no user, so they can't take an `AuthContext` | Name them as the exceptions |
| `architecture.md` | It says an admin adds people, resets passwords and revokes a user's sessions | Decision 2: by command. Resetting a password also revokes the sessions and keeps a leaver out. |
| `architecture.md` | One row per session can't recognise a token replaced several refreshes ago, and HTTPS isn't mentioned | Document both choices above |
| `domain.md` | Every table carries `workspace_id`, but users and sessions belong to no workspace | "Every table holding workspace data" |
| `domain.md` | The schema uses `chrono` | `Timestamp` from `jiff` |
| `domain.md` | It says IDs come from the `uuid` crate | `core` has its own small ID type |
| `quality.md` | Doesn't say the fast set needs Docker | Say so |
| `tasks.md` | Doesn't show the pieces moved above | Add them to tasks 6, 8, 11 and 22 |

### Main risk

`just dev` now compiles Rust, and the hook that runs it when a session starts stops after 5 minutes. If a first build doesn't fit, the step stops and Ahmed is asked.

## Evidence

Checked on 2026-12-27, on macOS unless stated. Rust tests are in `tests/`, unless another file is named. Browser tests are in `web/e2e/` and run the real release binary in three browsers, light and dark.

| Criterion | How it was shown |
|---|---|
| Commands create a workspace and an admin, no sign-up | `the_commands_create_an_admin_on_an_empty_database` in `binary.rs`, "an admin made by the commands logs in" in the browser, and `the_public_routes_are_exactly_the_approved_ones` |
| Closed routes answer 401 | `closed_routes_refuse_strangers`, over every route in the table |
| Same 404 for another workspace | `closed_routes_show_nothing_of_another_workspace` |
| Only the auth layer creates an `AuthContext` | Its fields are private to `crates/service/src/auth.rs`, so anything else doesn't compile |
| Unknown email and wrong password look the same | `a_wrong_email_and_a_wrong_password_look_the_same` |
| Sixth failed login refused, over two servers | `the_sixth_failed_login_is_refused`, and `two_servers_work_as_one` with two processes |
| Changes from another site refused | `a_change_from_another_site_is_refused` |
| Sessions page | `sessions_say_what_they_are`, and `pages.test.tsx` for what is shown |
| Revoked sessions | `a_revoked_session_cannot_refresh`, and "one session is revoked" in the browser. Access tokens last 10 minutes. |
| Changing or resetting a password | `changing_a_password_ends_the_other_sessions`, `resetting_a_password_ends_every_session` |
| Two tabs, and a reused token | `two_tabs_refreshing_at_once_stay_logged_in`, `an_old_refresh_token_revokes_the_session` |
| Cleanup | `cleanup_deletes_only_what_ended_long_ago` |
| Killed worker | `a_killed_workers_job_is_finished_by_another` in `binary.rs`, with real processes |
| `just dev` | `scripts/dev/environment.test.mjs`, and logging in by hand at the worktree's address |
| Three modes | `all_three_modes_start_answer_and_stop` in `binary.rs` |
| No secrets in telemetry | `telemetry_holds_no_secrets` in `binary.rs`, against a fake collector |
| Nothing sent until OTLP is configured | The real server ran for 13 s under requests. Address unset: its only connection was to Postgres. Address set: 8 connections to the collector. |
| Both pages in three browsers, light and dark | `sessions.spec.mjs`. How they look is not tested, because the design is being redone. |
| Delivery and first load | `front_end.rs`, `delivery.spec.mjs`, and the bundle budget check: 134.5 kB for the sessions page, the heavier one |
| Content security policy | "injected scripts don't run", with a control showing that they do without the policy. Every browser test fails on a violation. |
| Colours and durations | Searched `web/src` outside the theme files and found none. No automatic check. |

**Different from the plan**

- Everyone shares one refresh in a tab, and only a refused refresh logs out. A server error is shown instead.
- No code of ours for a missing chunk: TanStack Router already reloads the page once, and a browser test shows that it doesn't loop. In Safari it does so once per tab instead of once per update; after that the page asks to be reloaded.
- `@tanstack/router-plugin` came with the router: it generates the file-based routes `frontend.md` asks for.
- The bundle budget check now counts the heaviest page too, since each page is a chunk of its own. It is stricter than before.
- The killed-worker test failed on a busy machine, because it added its job before the queue was installed. The test was fixed.
- Removing a worktree sometimes left Vite's cache behind in `web/.vite`, the failure task 1 saw once. Reproduced, and fixed in the cleanup.
- Rust tests from two worktrees take turns, because their throwaway databases have the same names.
- The two sub-session steps ran as subagents of this session.

## Noticed, not done

- Changing a password doesn't limit wrong guesses of the current one. Someone at an unlocked browser could keep trying. The plan only limits logins.
- The front end look in `frontend.md` is being redone by Ahmed. The pages only use neutral tokens until then.
- The architecture test counts dependencies that are only declared for WebAssembly, so `core` can't use the `uuid` crate. Its IDs have their own small text form instead.
