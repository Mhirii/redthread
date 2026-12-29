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
| New items are internal, and notes private; a person must verify and publish | Nothing reaches a client by accident |
| Suggestions and discussions about a public card stay internal | Clients would read text nobody checked |
| Undo stops only when the same part of an item changed since, and never makes anything public | Moving a card shouldn't block undoing its title, and what a client read can't be taken back |
| An AI with the `approve` permission may confirm a hypothesis or root cause | v0 must work through MCP alone, and the report only holds confirmed things |
| An AI never replaces what a person entered, in any field and with any permission | A person's work is only changed by a person |
| Time left out of the numbers is set by a person | It changes numbers a client reads |
| Publishing only by a click in the app, never through MCP | The server can't tell the user's yes from the agent claiming it |
| SLAs required once per campaign, no built-in values | A verdict against invented limits means nothing |
| Ramp-up is analysed, never excluded | Real problems have shown up only there |
| Exact percentiles by default; JMeter and OctoPerf methods later | Clients compare tools, and users may want either one |
| Detection always uses the default method | Changing how numbers are shown must not change what is found |
| No AI scan of uploads | Costs money, sends potentially sensitive files to a model, and still misses things |
| Ask the user only when the answer changes the result | People hate being interrogated |
| Creating projects, campaigns and runs takes edit, not admin | Whoever runs the tests sets up the campaign |
| Someone with a role on the workspace and on the project gets the higher one | A role on a project adds access. It never takes any away. |
| A viewer learns of a run only through a public card | A name like "Retest after the crash" already says too much |
| A client gets what causes what as pairs, without the reason written on a link | A pair across a hidden step has no reason, author or ID, so a link that had one would give the step away |
| An internal link between two public cards gives a client no pair | Someone hid exactly that link, and a pair would show it |
| A run starts as a number, its name and type can come later | Files can be dropped at once |
| "Put it on the board" adds a card for each incident directly, without a decision for each | An algorithm may add symptoms, and one undo takes them back |
| It never changes a card that is there | New numbers come with Reconcile, for all cards at once |
| A card for an incident that a person removed stays away. One that went with an undo comes back with the next click. | Removing says no, and an undo only takes the click back |

## Front end, board and report

The look and behaviour behind these are in [design/](../design/HANDOFF.md).

| Decision | Why | Replaces |
|---|---|---|
| Three themes: Casebook (default), Clean, Detective. Each person picks one. | People like different things; the work is the same | One detective theme on every screen |
| Casebook is built first, Clean and Detective once most of the project works | Ahmed's choice | All three from the start |
| The detective idea lives on the board. Other pages only take its typefaces and colours. | It is a work tool, not a game | Office door, filing cabinets, case folder, typed sheets, "revoked" stamp |
| Light versions come later | Three finished dark themes first | Light and dark in v0 |
| One wording for everyone, in plain words | Testers, developers and managers read the same board | The Detective and Plain tones |
| Cards sit in problems: named groups on the board | A full board is unreadable without them | A flat board |
| The board arranges itself and never moves what a person placed | Order without losing someone's setup | - |
| Suggestions and open questions are dashed cards on the board. "For you" filters to them. | They make sense next to what they are about | The question tray, and suggestions shown only as a count |
| Evidence is drawn by the app from a short spec. The AI names the file and the lines, the system reads the values. | A drawing can't show something the file doesn't say | - |
| "Add it" is one click. The AI fills what was left open, marked until someone checks it. | People are in a hurry | - |
| Nothing unproven goes into any report or export | A consultant should never appear unsure | "Ruled out" and "Open questions" sections |
| Every run and every scenario gets a chart, then a table | That is how the team reports | Tables only |
| The report view follows the theme, the export always uses the team's style | - | "Exported reports always use the light version" |
| Viewers get no report in the app, an editor hands them the file | A report is full of numbers of whole runs, which a viewer may not see | A report page for viewers |
| PowerPoint comes before the template of a team and before the zip, written by our own code | People hand over slides, and few kinds of slide need no library | PptxGenJS in the browser: the report would be put together twice, and no agent could ask for the file |
| Slides have a chart with two lines and gaps, and no preview | It is a real chart, and the file itself shows how it looks | Four lines and shaded time, as on the page |
| The Markdown file has tables and no charts, until the zip | One file can't hold pictures | The chart before every table, in this file |
| "Only what matters" is a run over a limit or with a finding, and the baseline | Those are what a client asks about | - |
| The fixed sentences of the report are in `en.json`, like all other text | An operator can reword them | Sentences in the code |
| No single key shows something to the client, and "accept the rest" leaves it out | It can't be taken back | - |
| Confirming a card also counts as checking it | Whoever confirms has read it, and a second button would only be pressed without looking | - |
| Showing a card to the client also shows its links to cards that they already see, and says so | Two cards without what connects them explain nothing | - |
| "On the same clock": up to three measurements of one card on one time axis | It shows what came first, which is what a cause depends on | - |
| Undo and redo also have buttons on the board | Not everyone knows the keys | Only a key and the toast |
| A person or robot icon shows who made a card | Initials don't say whether it was an AI | Initials in the corner |
| The front end may start before the reality check | Ahmed lifted the rule. The check itself stays. | "Detection must pass a check on real runs before the front end is built" |

## Technology

| Decision | Why |
|---|---|
| Rust only on the backend, no Python or Go | One language; the strict compiler helps with AI-written code |
| DataFusion, not DuckDB or Polars | Pure Rust, SQL for agents, easy to extend |
| Postgres, not SurrealDB | Mature, and clients' teams know how to run it |
| No Redis or Memcached | Postgres covers the queue, live updates and sessions. Valkey if that ever changes. |
| `graphile_worker` for jobs | MIT, retries and scheduling built in. Worker recovery must be turned on. |
| One analysis at a time in the whole installation | It is long and heavy, and uploads must always find a free worker. If waiting gets too long, there can be one per project. |
| The analysis reads the results a third time, instead of writing rows while matching | Matching can change with a click, and the rows depend on what it found |
| Every object and upload of an analysis is noted in Postgres before it is written | Whatever a killed worker left can be found and deleted |
| Phases and figures show before SLAs are set | They are true without limits, and help to choose them. Only the verdict and the incidents wait |
| The cascades of a run are stored next to its rows | They need what only the results say, and new limits must not read those again |
| What runs are compared by is stored in Postgres, for every run | It is small, any run can become the baseline, and one transaction can see that it changed and ask for the other runs |
| New limits don't make the baseline ask for the other runs | Only a summary that differs does. Otherwise each run would be analyzed twice. |
| Moved phases are kept when the files of their run change, but don't count | Leaving a file out and taking it back must not lose them |
| Edges come with the guess they were made for, and another one is refused | Otherwise edges for an older guess would count as if they fitted |
| Detection goes by the moved phases too | A person who moves an edge says when the level began, and an incident must name a phase that the page shows |
| With several baselines, the one with the lowest number counts | It is the same one every time, and nobody has to choose |
| Obliterating a project leaves old versions in S3, so the bucket must not keep any | `object_store` can't delete them |
| The dialog says that backups keep a copy until they expire, without a date, and nothing is said when a banished project is obliterated after its days | Redthread doesn't know when backups expire, and the project's name is gone by then |
| S3 API only, RustFS by default, not MinIO | MinIO is no longer maintained. Azure Blob is out because it doesn't speak S3. |
| The binary serves the front end; no Nginx or Caddy in production | One thing to deploy |
| React Flow with PixiJS threads on top, not tldraw | No licence to buy and no logo |
| Our own `physics` crate, not a physics engine | Small, and shared by later effects |
| The content security policy allows `'wasm-unsafe-eval'` | The threads need WASM. It allows nothing else, and `eval` stays blocked. |
| A screenshot that isn't uploaded yet is drawn on a canvas | The content security policy stays as it is. An `img` would need `blob:` in it. |
| `physics` exports plain functions, without `wasm-bindgen` | Only numbers cross over, and there is one tool less to install |
| The switch for low effects belongs to the browser, not to the person | It depends on the computer |
| So does the switch for movement, which wins over what the computer asks for | Someone can want a calm system and a board that moves |
| The board has the shape 16 to 9, not that of the window | Two people see the same board, and it doesn't jump when a panel opens |
| Quiet links are SVG under the cards, not on the PixiJS canvas | They never cross a text, and work without WebGL |
| React Flow's name isn't shown on the board | Its licence allows hiding it. Its makers ask for a subscription in return, which is still to be decided. |
| The board is arranged in the browser, not by the server | Only the browser knows how tall a card is |
| The fake backend repeats `core`'s rules in TypeScript, not in WASM | The page also needs the link rules while someone drags. The same cases run against both. |
| Zustand and TanStack Query, not Redux | Smaller and simpler, with server data kept apart |
| No limit on the size of a page. The sizes are only printed. | No feature is given up for load time. This replaces the limits of 150 and 350 kB. |
| A loading screen in a detective's voice | It covers the wait that a big page brings. An exception to one wording, and to humour only when deleting. |
| The front end's components are tested on a page of their own in real browsers, not in Vitest | Focus, keys and contrast can only be checked in a browser |
| `@axe-core/playwright` for the accessibility check | MPL-2.0, used as a tool only |
| Oxlint and Oxfmt, not Biome | Real type-aware checks |
| `jiff` for time, never `chrono` | Works with sqlx and `ts-rs`, and one time library is enough. `chrono` only exists inside other libraries, such as `object_store`. |
| `object_store` as the S3 client, behind our own interface | DataFusion uses the same one, and any replica can continue an upload. `rust-s3` fails the licence check, and `aws-sdk-s3` is larger. |
| A licence exception for `webpki-root-certs` alone | `object_store` names it for WebAssembly only, so it is never compiled into Redthread |
| `core` has its own small types for IDs and time | `uuid` and `jiff` declare dependencies that do I/O |
| Rules are checked when a change is made, not when old history is replayed | A stricter rule later must not break an old board |
| Suggestions are in the op log, and hold a list of changes | Only what is in the log can be undone, and "add this and connect it" is one decision |
| How sure an AI is has three steps: low, medium, high | A percentage would look measured |
| Algorithms add questions about the script without asking | A question changes no conclusion, and someone answers it anyway |
| Undo puts back the parts each record replaced | It works the same for every change, also future ones |
| Types from `ts-rs`, not OpenAPI | `openapi-typescript` breaks on TypeScript 7 |
| proptest, not Hegel | Hegel is still in beta |
| Parquet and aggregates come with detection, not with the parser | Detection reads them first, and DataFusion decides which Parquet version fits |
| One detector for spikes, bursts and change points | They differ only in how long they last |
| What is normal comes from the best 5 minutes of the same step | An average of the whole step would hide a problem that lasts for half of it |
| Two stretches are one incident when they share half of the shorter one | With any overlap, a chain of short ones would turn a whole run into one incident |
| The numbers of the detector are in one file, each with a test on both sides | They come from simulated runs, so the check on real tests may change them |
| The image is published in GitHub's registry, private like the repo | No other account, and only the tag workflow may write there |
| Grafana for development only | It is AGPL, which isn't on our list. It runs from its own image, and we neither ship nor change it. |
| Our own script for the licences file, not `cargo-about` | The build has everything it needs already, and compiling another tool takes minutes in each image |
| Credentials are removed inside the parser | No later code can store, log or show them |
| Default linker, not Wild or mold | The gain is milliseconds |
| What the JTL says about a dependency is kept per run, not on the dependency | Two runs can share a JMX, and each has its own results |
| A request that doesn't run every time counts with its last run in the thread, even from an earlier iteration | A login in a Once Only Controller serves every later iteration |
| The self-check needs 5 runs after a failure, half of them failing, and twice as often as otherwise | Fewer could be chance, and a request that fails anyway shows nothing |
| `vars.get` is recognised like `vars.put`, as a guess | A script that builds a header from the token would break the chain from the login |
| A page that lost its connection gets the whole board again, not everything since its last position | One path instead of two, and a client has no position to ask from |
| Tokens of AI agents don't expire | An agent would stop in the middle of its work. The sessions page shows when each was last used, and revoking works at once. |
| A request with an `Authorization` header never uses the cookie | It skips the check of `Origin`, so it must not act as whoever is logged in |
| A token can't undo or rename a project | Both stay with a person, and undo takes back that person's own changes |
| No Tasks extension for MCP | No tool has to wait. Uploads and requests answer at once, and `get_job_status` tells the rest. |
| `wait_for_request` is the one MCP tool that waits, at most 50 seconds | An agent hears of a question in the app at once, and many clients give up on a call after a minute. It asks the database again and again, so it works on every server |
| An agent that is silent for 10 minutes loses its request | Otherwise it would wait forever for one that has stopped |
| A request to an AI belongs to the person who asked, and not even an admin sees it | It is work of that person's agent, with that person's view. The question and the answer are in the discussion of the card for everyone who sees it. |
| The number of a claim works only with the token that got it | Two agents of one person can't get in each other's way |
| The list of MCP tools is a plain table in the code, without the macros of `rmcp` | The test that walks over all tools reads the same table, so a new tool can't be missed |

## Process

| Decision | Why |
|---|---|
| People are managed by commands on the server in v0, not in the app | No extra page, routes or second kind of admin. The catch: adding a colleague takes access to the server. |
| Installation leaves task 6 for a row of its own, and Parquet in S3 goes to task 10 | Nothing needs either sooner, and task 6 was too big |
| `just check` needs Docker | Login is tested on a real Postgres |
| A written and approved plan before any code | Keeps scope tight |
| Heavy checks run locally, GitHub runs a short set | Limited free CI minutes |
| On GitHub, the Rust tests run only on `main`, no longer on pull requests | They run locally before a pull request is opened, and didn't fit into its 15 minutes. The catch: a failure that only shows on Linux is seen after the merge. |
| Before v0, browser tests run only in Chromium, and no speed test runs before a merge | Both cost minutes before every merge, for a tool without users yet |
| Slower benchmarks warn, they don't fail | A feature may be worth its cost |
| Only synthetic data in the repo | Potentially sensitive data must never leak |
| Claude Code may read the real files in `local-data/`, but never change or delete them | They come from a test environment, and only with them does it see how the app does in real work |
| No hook that blocks edits to tests, lint settings or CI files | Such changes are often wanted, and the pull request review catches the bad ones |
| Worktree ports are 7700 to 7799 | Five-digit ports starting with 77 are above the highest possible port, 65535 |
| No work against hostile files beyond the limits that exist | It is an internal tool, and the files come from colleagues |
