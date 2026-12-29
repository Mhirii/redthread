# Architecture

Stack, access, storage, scaling, observability and the repo layout.

| Part | Choice |
|---|---|
| Backend | Rust only |
| Frontend | React and TypeScript, with types generated from the Rust ones by `ts-rs`. Full list below. |
| Board | React Flow: pan, zoom, drag, cards as React components |
| Threads | PixiJS (WebGL), one transparent canvas over the cards |
| Physics | Our own small `physics` crate in Rust, compiled to WASM |
| UI animation | Motion: fan, cards making room, panels |
| Multiplayer, later | Yjs, or broadcasting the op log if that proves enough |
| Query engine | Apache DataFusion over Parquet |
| State | Postgres |
| Files | Any S3-compatible storage, RustFS by default, through `object_store` |
| Job queue | `graphile_worker`, on Postgres |
| Queue, live updates, sessions | Postgres. No Redis or Memcached. |
| Front end delivery | Embedded in the Rust binary. No Nginx or Caddy. |
| MCP | `rmcp`, the official Rust SDK, on the 2026-07-28 spec |
| PowerPoint, in v1 | `ppt-rs`, once tested with the real team template |
| Deployment | Docker Compose first, Helm in v1 |

DataFusion covers what the aggregates need: Parquet registration, SQL and `date_bin` for time buckets. Use version 56 or later for `ASOF JOIN`, which matches each JTL bucket with the nearest metric sample in time:

- The metrics side must fit in memory, so join aggregates, never raw data.
- It always takes the nearest earlier (or later) sample, however old. Add a maximum gap, or a hole in the metrics gets filled with a stale value.
- Two samples with the same time and key give a random pick, so remove duplicates first.

Pin versions and have Claude Code read the current docs before writing against DataFusion or `rmcp`.

## Licences

Redthread must be sellable with no licence to buy and no third-party logo or "made with" mark.

- Checked on npm: React, React Flow, PixiJS, Motion and Yjs are all MIT.
- React Flow shows a small link by default. Hide it with `proOptions={{ hideAttribution: true }}`; MIT allows that.
- tldraw is ruled out, because commercial use needs a paid licence or a watermark.
- Fonts, textures and icons follow the same rule: OFL, CC0 or made by us. Typefaces may also be Apache-2.0. No stock images with unclear terms.
- MIT and Apache still require shipping their notices. `web/scripts/notices.mjs` makes one text file with all of them in each build, and the About page links to it. It takes the crates that `cargo tree` names for Linux on x86-64, the npm packages that ship, Tailwind's base styles and the typefaces, and what they carry inside. Macros and tools that only run while building are left out. A package without a licence file gets the standard text from `web/scripts/licences/`, and without one the build fails.
- CI fails on any licence outside the allowed list, for Rust (cargo-deny) and npm packages alike.

## File storage

- The code speaks the S3 API only. Endpoint, region, bucket, credentials and path-style addressing come from config.
- RustFS is the default in Compose: written in Rust, Apache 2.0, stable since version 1.0. Anyone can point Redthread at another S3-compatible service instead, with no code change.
- It is young, and its beta versions had serious security holes. Use 1.0 or later, pin the version, keep it updated, replace the default credentials at install, and keep it on the internal Compose network with no published port.
- The credentials come from the environment only, never from a flag. The bucket must exist already.
- In Compose, a container with `rustfs/rc` creates the bucket at each start and ends. Redthread waits for it.
- `object_store` stays behind our own small interface, `Objects`. The fast tests use one in memory, which passes the same test as the real ones.
- Don't use features specific to one S3 server. The storage tests run against RustFS and SeaweedFS, in the [heavy set](quality.md#quality-gates), so swapping really works.

## Front end delivery

- The built SPA is embedded in the binary, so there is one thing to deploy.
- Assets are pre-compressed at build time with Brotli and gzip.
- Hashed assets are cached forever. `index.html` is never cached.
- Unknown paths return `index.html`, except under `/api`, `/mcp` and the assets path, which return a real 404.
- A strict content security policy blocks inline scripts, other sites' scripts and framing. It allows WASM, which the threads need, and still blocks `eval`.
- What the operator replaces is inside `index.html`, as data in a `meta` tag. It needs no route of its own, and the policy stays as it is. That page is then sent uncompressed.
- During a rolling update, an old page can ask for a file the new version doesn't have. When a chunk fails to load, reload the page once.

### The operator's own text

`TEXT_FILE` names a JSON file with the lines to replace. The names are those in [en.json](../web/src/text/en.json), joined with dots:

```json
{
  "login.title": "Welcome to the bureau",
  "errors.unreachable": "The server can't be reached. Call the helpdesk."
}
```

- Anyone who can open the login page can read every replaced line, also those that only show after logging in. Don't put anything secret there.
- The server reads it once, at start. Every server needs the same file.
- A bad line is logged by name, never with its text, and the original is used. If the name can't be one, such as a whole sentence, it isn't logged either. It is bad when its name doesn't exist, when it isn't text, when its words in braces differ from the original, or when it is empty and may not be. [can-be-empty.json](../web/src/text/can-be-empty.json) lists the few that may.
- A file that is missing or isn't valid JSON stops the start, like any other wrong setting.

## Scaling

Redthread runs with one replica or many, without sticky sessions. One binary has three modes: `server`, `worker` and `all`. Small installs run `all`; bigger ones scale servers and workers separately, so a heavy JTL never slows the API. `redthread analyze <folder> --slas <file>` is the same binary without any of that: it reads the files of a folder and prints what they show.

- **No shared state in memory or on local disk.** Everything lives in Postgres or S3. Local disk is only a cache of Parquet files that can be lost at any time, with a size limit, and holds each file while it is read (`TEMP_FOLDER`, up to 4 files at once, each as big as its upload). The one analysis that runs keeps there a results file, the rows of the run, and what its queries can't hold in memory. A worker that is killed can leave a folder `redthread-analysis-…` behind.
- **Jobs:** `graphile_worker` on Postgres, so two workers never take the same job.
  - **Turn on worker recovery.** It is off by default, and without it a job stays locked for 4 hours after its worker crashes. With it, another worker takes over after about 5 minutes; tune that in config.
  - Parsing is heavy CPU work. Run it off the async threads, or the worker misses its heartbeats and a healthy job looks dead.
  - Jobs must be safe to run twice.
  - The queue gives a job its try back when its worker dies. A file that kills its worker would then be tried forever, so its starts are counted in the file's own row.
  - A worker that stops hands the file it reads back, and that start doesn't count.
  - It has one maintainer and is still before 1.0. Pin the exact version and keep it behind our own small queue interface, so it can be replaced.
- **Analysis:** the job `analyze_run` writes the rows of a run to S3, and then what they show. It is asked for whenever a file or a correction changes, whenever matching ends, and for a whole campaign when its SLAs or its baseline change, or for one run when a person moves its phases, then from the rows in S3. What other runs are compared with is a short summary of each run in Postgres, so an analysis never needs the rows of the baseline, and nothing waits for it. The section "Release after release" of a project reads the newest 60 of these summaries when someone opens it, and stores nothing. When the baseline ends with another summary than before, it asks for the other runs in the same transaction. The hourly job asks for what an update made old. It does nothing while a file is still read or matched. Only one runs at a time in the whole installation, through a named queue, so uploads always have a worker. DataFusion has a runtime of its own there, up to `QUERY_MEMORY_MB` (512) of memory and `QUERY_DISK_GB` (20) in `TEMP_FOLDER`.
- **Queries of agents and cards:** a server runs up to two at once on the rows of a run, each with a runtime of its own and the same two limits. The rows stay in S3, and only what a query can't hold in memory goes to `TEMP_FOLDER`. The limits are in [mcp.md](mcp.md).
- **Obliteration:** the job `obliterate_project` waits for the running jobs of the project, then deletes its files and its rows. It is asked for by an admin, and by the hourly cleanup once `BANISHED_RETENTION_DAYS` are over. After a failure it is tried again, at the latest an hour later.
- **Scheduled work**, such as session cleanup, goes through the same queue, so it runs once and not once per replica.
- **Live updates:** Postgres `LISTEN`/`NOTIFY` between replicas, then server-sent events to the browser. Notifications carry only the campaign and the op number, because their size is limited. Each server has one listener for all its open pages. The first event of a page is the whole board, and later ones only what is different for this person. After a lost connection, a page gets the whole board again.
- **Op order:** the op number is assigned under a lock on the campaign, so two replicas can't write the same one.
- **Uploads:** parts of 8 MiB go to S3 as a multipart upload, with progress kept in Postgres, so any replica can take the next part and an upload can resume.
  - A server claims a part in Postgres before sending it. Otherwise, two copies sent at once could leave S3 and Postgres with a different one, and the upload could never finish. A claim ends after 2 minutes, in case its server died.
  - Finishing can be asked again at any point, also after a server died between S3 and Postgres.
  - Each server holds at most 8 parts in memory.
  - Keys in S3 start with the project's ID and never hold a name. Obliterating a project deletes everything in that folder.
  - When S3 is down, only what needs a file fails. `/readyz` checks Postgres alone.
- **MCP:** `rmcp` runs in stateless mode, for older clients too, so each call can go to another server. No tool waits for a long job such as parsing: it answers at once, and `get_job_status` tells the rest.
- **Login rate limits** are counted in Postgres, and all replicas share the same JWT keys from config.
- **Migrations** run behind a Postgres advisory lock. They stay compatible with the previous version, so old and new replicas can run side by side during an update.
- **Health and shutdown:** separate liveness and readiness endpoints. On shutdown, stop taking work, finish requests and hand running jobs back to the queue.

Add a cache server only if live multiplayer ever outgrows Postgres. If so, use Valkey.

## Observability

From the first endpoint, with OpenTelemetry for all three signals.

- **Traces:** one trace from the upload request through the queue to the end of the job, across replicas. Spans for parsing stages, queries, S3 and MCP calls.
- **Metrics:** request rate, errors and duration per route; queue length and job time; lines parsed per second; DataFusion memory; live connections; MCP calls per tool; proposals accepted against denied, which shows how good the detection is. Durations are counted in steps from 5 ms to 5 minutes, and lines per second from 10,000 to 10 million.
- **Logs:** structured JSON with the trace ID.
- **Never in any of them:** file contents, labels, URLs from a JTL, note text, tokens or emails. IDs only.
- Exported over OTLP to wherever the operator chooses, Grafana included. Off until configured, and nothing is ever sent to us.
- The development Compose file includes a local Grafana stack with one ready dashboard.

## Backup and restore, after v0

- `redthread backup` and `redthread restore` on the command line, covering Postgres and S3 together, so cards never point to missing files.
- Restore checks the version and re-applies the list of obliterated projects.
- Until then, the install docs say what to back up and in which order.

## Backend performance

- Stream everything: uploads, parsing and Parquet writing. Memory use must not grow with file size.
- The API reads aggregates, never raw samples, except for a drill-down on one time window.
- Limit memory and concurrency for DataFusion queries, so one big query can't take a replica down.
- Load the board in one request, then only send changes.
- Benchmark parsing, aggregation and board loading ([quality.md](quality.md)).
- Load test Redthread with JMeter and investigate the result in Redthread.

## Access

Built first, so no feature is written without it and patched later.

- Email and password login, with JWTs for the session.
- Service functions take an `AuthContext` that only the auth layer can create. Forgetting the user is then a compile error, not a hole found later. Login, refresh, background jobs and the commands typed on the server have no user, so they are the exceptions. Jobs and commands sit in types of their own that the API never receives.
- Routes are closed by default. The few public ones, such as login, are on an explicit list.
- A CI test calls every route without a token and with a user from another workspace, and expects a refusal.
- Passwords are hashed with Argon2id, and login attempts are rate limited.
- A JWT can't easily be revoked, so access tokens are short-lived and a refresh token is stored in Postgres. In the browser, both go in `HttpOnly` cookies, with CSRF protection.
- AI agents use tokens of their own, each made by one person. A token doesn't expire. It ends when that person revokes it, logs out everywhere else, or gets a new password.
- **A request with an `Authorization` header counts as one with a token.** It never falls back to the cookie, and isn't asked for its `Origin`. It works only on routes marked for tokens in `routes.rs`: `GET /api/projects`, the two that send a part of a file and finish an upload, and `/mcp`, which takes nothing else. Every other route refuses it, except the public ones that only read.
- `AuthContext` says whether a person or an agent is asking, and its `actor()` is the only place that builds one of the two. Sessions, passwords, tokens, corrections of the script, undo and renaming a project refuse a token in the service too, so no tool leads around it.
- The words of a search are in the body of its request, never in an address, a log, a span or a metric.
- A token for public things only makes its person a viewer, for every project and in every list.
- **Sessions page:** each user sees everything logged in as them, browsers and the tokens of AI agents, and can revoke any of it.
  - Each entry shows a label ("Chrome on Windows", or the name of the token), when it was created and when it was last used. The current session is marked.
  - Browser labels come from the user agent. Tokens are created and named on this page, and shown only once. Whether one sees only public things is chosen then. Whether it may accept suggestions is a switch, off at first.
  - Revoking a browser blocks its refresh token, so it is logged out when its short access token expires. Tokens are checked on every call, so revoking one works at once.
  - "Log out everywhere else" button. Changing or resetting a password revokes all other sessions. Each of these also revokes all tokens.
  - Revoked entries are marked, not deleted right away, and tokens are stored hashed.
  - **One row per session, not per token.** Refreshing swaps the token hash in the same row, so the table grows with logins and not with every refresh.
  - If an already replaced refresh token is used again, treat it as stolen and revoke that session. The previous token keeps working for 10 seconds, so two browser tabs refreshing at once don't trigger it. The row only knows the last two tokens, so any other secret counts as an old one: knowing a session ID is enough to end that session, but never to get in.
  - **Cleanup:** an hourly worker job deletes sessions that expired, and sessions and tokens that were revoked, longer ago than the retention period. The default is 90 days, set in config. Index the columns it filters on.
  - Users only see their own sessions. When someone leaves, resetting their password revokes all their sessions and keeps them out.
- No open sign-up. In v0, people are managed with commands on the server: `workspace create`, `user add`, `user set-role` and `user reset-password`. `user set-role --project` gives a role on one project only. A page comes with role management.
- **HTTPS** is handled by the operator's own proxy, whose address goes in config so that rate limits see the real client. In Compose, the network has a fixed gateway, because that is what Redthread sees of a proxy on the same machine. Plain HTTP only works on `localhost`, unless a setting allows it. Cookies are `Secure` when the public address is HTTPS.
- Password reset by email, SSO and two-factor wait.

## Workspace layout

```
README.md            what it is, and links to the docs
CLAUDE.md            short: rules, commands, where things are
justfile             check, merge-check, release, dev
Cargo.toml           workspace; all versions pinned here
deny.toml
.claude/             settings, hooks, skills
.github/workflows/   pr, tag, daily

crates/
  core       domain types, ops, visibility, validation, red thread. No I/O.
  ingest     JTL, JMX, JMeter log and CSV parsers
  script     script model: nesting, label matching, dependencies, gaps
  analysis   aggregates, SLA checks, detection. The only crate using DataFusion.
  storage    Postgres, S3, job queue, migrations
  service    use cases and permissions
  report     Markdown, later PPTX
  api        HTTP, live updates, serves the SPA
  mcp        MCP tools
  physics    simulations for the board, compiled to one WASM file
  testgen    synthetic JMX, JTL, logs and metrics with known faults
bins/
  redthread  thin main: server, worker or all

web/src/
  routes/      one file per route: login, projects, campaign, upload, report, settings
  board/       canvas, cards, threads
  report/      the report and what it rests on
  ui/          shared themed components
  theme/       three themes: colours, sizes, durations, typefaces
  api/         real client and fake backend
  state/       Zustand stores
  generated/   types from Rust, and routes; never edited by hand

skills/        the Claude Code plugin: skills and MCP connection
tests/         end to end, multi-replica, leak, benchmarks
deploy/        Dockerfile, Compose, later Helm
docs/          one file per topic, plus plans/ with one work plan per job
design/        the agreed look and behaviour of the front end; reference only
local-data/    potentially sensitive test data; ignored by git
```

- **Dependencies go one way.** `api` and `mcp` call `service` and never `storage`, or permissions and visibility get bypassed. A test checks it.
- **`physics`** has a module per effect (`rope.rs` first), plus `world.rs` with one shared clock and sleep rule, so an idle board stops completely. It only computes positions and knows nothing about cards or colours. The front end reads all positions from one shared buffer. Only numbers cross over, so it exports plain functions, listed in `lib.rs` and `web/src/board/physics.ts`, and needs no binding tool. Vite builds it when something asks for it, so building the front end needs the Rust compiler.
- `routes/` files stay thin: load data, lay out the page. Real components live in `board/`, `report/` and `ui/`.
