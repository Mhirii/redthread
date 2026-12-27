# Decisions

One line per decision, and why. Read this before proposing an alternative. To change one, add a new line that says what it replaces.

## Product

| Decision | Why |
|---|---|
| Standalone product, not part of another platform | Must be sellable on its own |
| Self-hosted first, SaaS later | Potentially sensitive data often can't leave a company's network |
| JMeter only in v0 | It is what the team uses; k6 later |
| One board per campaign, with a run filter | Reports cover several runs; a single run is a campaign of one |
| Fixed node and link types | The AI and the report must know what each one means |
| Detection must pass a check on real runs before the front end is built | Everything depends on it finding real problems |
| Login is built first | Adding it later leaves gaps |

## Behaviour

| Decision | Why |
|---|---|
| Code first, AI only for the gaps | Cheaper, repeatable, works without AI |
| AI proposes, a person decides | Trust in the board and the report |
| New items are internal; a person must verify and publish | Nothing reaches a client by accident |
| Publishing only by a click in the app, never through MCP | The server can't tell the user's yes from the agent claiming it |
| SLAs required once per campaign, no built-in values | A verdict against invented limits means nothing |
| Ramp-up is analysed, never excluded | Real problems have shown up only there |
| Exact percentiles by default; JMeter and OctoPerf methods later | Clients compare tools, and users may want either one |
| Detection always uses the default method | Changing how numbers are shown must not change what is found |
| No AI scan of uploads | Costs money, sends potentially sensitive files to a model, and still misses things |
| Ask the user only when the answer changes the result | People hate being interrogated |

## Technology

| Decision | Why |
|---|---|
| Rust only on the backend, no Python or Go | One language; the strict compiler helps with AI-written code |
| DataFusion, not DuckDB or Polars | Pure Rust, SQL for agents, easy to extend |
| Postgres, not SurrealDB | Mature, and clients' teams know how to run it |
| No Redis or Memcached | Postgres covers the queue, live updates and sessions. Valkey if that ever changes. |
| `graphile_worker` for jobs | MIT, retries and scheduling built in. Worker recovery must be turned on. |
| S3 API only, RustFS by default, not MinIO | MinIO is no longer maintained. Azure Blob is out because it doesn't speak S3. |
| The binary serves the front end; no Nginx or Caddy in production | One thing to deploy |
| React Flow with PixiJS threads on top, not tldraw | No licence to buy and no logo |
| Our own `physics` crate, not a physics engine | Small, and shared by later effects |
| Zustand and TanStack Query, not Redux | Smaller and simpler, with server data kept apart |
| Oxlint and Oxfmt, not Biome | Real type-aware checks |
| `jiff` for time, never `chrono` | Works with sqlx and `ts-rs`, and one time library is enough |
| Types from `ts-rs`, not OpenAPI | `openapi-typescript` breaks on TypeScript 7 |
| proptest, not Hegel | Hegel is still in beta |
| Default linker, not Wild or mold | The gain is milliseconds |

## Process

| Decision | Why |
|---|---|
| People are managed by commands on the server in v0, not in the app | No extra page, routes or second kind of admin. The catch: adding a colleague takes access to the server. |
| `just check` needs Docker | Login is tested on a real Postgres |
| A written and approved plan before any code | Keeps scope tight |
| Heavy checks run locally, GitHub runs a short set | Limited free CI minutes |
| Slower benchmarks warn, they don't fail | A feature may be worth its cost |
| Only synthetic data in the repo | Potentially sensitive data must never leak |
| No hook that blocks edits to tests, lint settings or CI files | Such changes are often wanted, and the pull request review catches the bad ones |
| Worktree ports are 7700 to 7799 | Five-digit ports starting with 77 are above the highest possible port, 65535 |
