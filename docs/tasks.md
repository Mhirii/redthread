# Tasks

The ordered task list with its status, and what each phase must reach.

Login first, so nothing is ever built without it. Then the parser, then a check that detection works on real tests. Then the whole front end, which doesn't wait for that check. Then make it work one feature at a time. The board is the product, so its feel gets settled early and shows what the backend really needs.

## Big tasks

**P1:** v0 doesn't work without it. **P2:** belongs in v0, but can slip. **P3:** after v0.

| Order | Task | Priority | Needs | Status |
|---|---|---|---|---|
| 1 | Repo, CI and synthetic test data | P1 | - | done |
| 2 | Login, sessions page, workspaces and permission checks | P1 | 1 | done |
| 3 | JTL and JMX parsing: user actions, nesting, label matching | P1 | 1 | done |
| 4 | Script model: variables, dependencies, self-check | P1 | 3 | done |
| 5 | Reality check: detection on real runs with text output only, and a Heimr trial | P1 | 4 | in progress |
| 6 | Upload and parse results view | P1 | 2, 3, 4 | in progress |
| After 6 | Installation and dashboard: the container image, production Compose, licences file, smoke test, and the local Grafana with its dashboard | P1 | 6 | in progress |
| 7 | Board types and op log format | P1 | 1 | done |
| 8 | Full front end on the fake backend | P1 | 7. The upload pages also need 6. | done |
| 9 | Real board storage: nodes, links, accept and deny, visibility with `visible_to`. Banishing and obliterating a project. | P1 | 2, 7, 8 | done |
| 10 | Incidents and cascades on the board, with the SLA settings | P1 | 4, 9 | in progress |
| 11 | MCP server | P1 | 9, 10 | done |
| 12 | Red threads from confirmed chains, then the report as a Markdown file, client and internal | P1 | 9, 10 | done |
| After 11 and 12 | What both left open: the report page in the app, drawings on evidence, Reconcile, script gaps, and the plugin for an agent ([plan](plans/after-12-report-and-agent.md)) | P1 | 11, 12 | to do |
| After the try-out | What stopped a performance engineer with real files: a root cause by hand, error codes on cards, a report to deliver, fewer problems, small things ([plan](plans/after-tryout.md)) | P1 | 11, 12 | to do |
| After 12 | Clean and Detective, and the theme picker ([plan](plans/after-12-themes.md)) | P1 | 8, 12 | done |
| 13 | Full run on real data | P1 | 1 to 12, and the rows named "After" | to do |
| 14 | JMeter logs and injector problems ([plan](plans/14-to-16-more-evidence.md), parts 4 and 5) | P2 | 10 | done |
| 15 | Metrics CSV upload ([plan](plans/14-to-16-more-evidence.md), parts 1 and 2) | P2 | 10 | done |
| 16 | Screenshots as evidence ([plan](plans/14-to-16-more-evidence.md), part 3) | P2 | 9 | done |
| After 14 and 15 | What a run says without anyone asking: clues on the run page, and hypotheses without an AI ([plan](plans/analysis-ideas.md)) | P2 | 14, 15 | in progress |
| After 16 | Files that describe themselves, and a search that finds them ([plan](plans/files-that-describe-themselves.md)) | P2 | 14, 15, 16 | in progress |
| After 20 | The AI does the whole job through MCP: it sees everything, does everything, and knows what matters ([plan](plans/ai-does-the-work.md)) | P1 | 11, 20 | in progress |
| 17 | Zip export and history mode | P2 | 9, 12 | to do |
| 18 | JMeter and OctoPerf calculation methods | P3 | 10 | to do |
| 19 | Tempo, Grafana and Dynatrace imports | P3 | 15 | to do |
| 20 | PowerPoint and PDF export | P3 | 12 | PowerPoint is done, without a template. PDF is to do |
| 21 | Built-in AI | P3 | 11 | to do |
| 22 | Helm chart and full role management | P3 | 2 | to do |
| 23 | Before the first client: licence, pricing, and checking that the name is free (domain, GitHub, trademark) | P3 | 13 | to do |
| 24 | Datadog, k6, multiplayer, client branding, then SSO and SaaS | P3 | v1 | to do |

Task 7 can run in parallel with 3 to 6. The phases below give the detail.

**Moved out of tasks 2 and 3**, to the task that first needs them:

| Task | Also brings |
|---|---|
| 5 | Parquet, aggregates and the DataFusion memory limits; the load shape of plugin thread groups, if the real scripts have them |
| 6 | Projects, campaigns and runs, and roles on a project; the S3 client and its storage tests; the multi-replica test, for uploading and reading; a trace that follows a job through the queue; the check that migrations apply to the previous version; the upload size limit, the import settings, included JMX files, keeping the originals in S3, and the parsing job with its span and metrics |
| After 6 | The container image, production Compose, licences file, smoke test, and the local Grafana with its dashboard |
| 8 | As its first pull request, which doesn't wait for tasks 6 and 7: the theme file, the typefaces, and the final look of the login and sessions pages with the components they need. Then the operator's text file, About page, automated contrast check. |
| 9 | The part of the multi-replica test where two people edit one board |
| 10 | Moved out of task 6: writing the rows as Parquet to S3, because nothing before task 10 reads them on the server |
| 11 | MCP tokens on the sessions page, and telling people from agents. Moved out of task 10, with Reconcile: updating the numbers of cards that are on the board, `recurs` links, cards whose incident is gone, and suggestions by an algorithm. |
| 22 | The page to manage people |

**Phase 1: login and parsing work for real**

1. Cargo workspace, Claude Code and git hooks, worktrees, the fast set, the PR workflow, and a first `testgen` with the login cascade and clean run scenarios
2. Server, Postgres, login and the sessions page ([Access](architecture.md#access)), before any other endpoint exists. This includes the `AuthContext` type, closed-by-default routes and the test that checks every route, the single binary with its three modes, the embedded front end, the job queue with worker recovery on (session cleanup is its first job), OpenTelemetry, and colour tokens. The only UI is the login and sessions pages.
3. JTL and JMX parsing, label matching, nesting
4. Variables, dependencies, self-check
5. Reality check (below)
6. Upload and a parse results view

Done when a logged-in user can upload a real JTL and JMX pair, and the result shows the right user actions, nesting and dependencies.

**The reality check**

The whole product depends on detection finding what an engineer would find. So test that early. The front end may start before it.

- There is no `redthread anonymize`. Claude Code may read the real files to debug a problem, but never changes them.
- `redthread analyze <folder>` runs the SLA checks, phases, incidents and cascades, and prints plain text. No server, no board.
- Run it on three real tests from one campaign: baseline, average and peak.
- **The answer key is the report already written for those tests.** Ahmed drops it next to the files. Claude Code runs `analyze` first, then compares its output with the report, and lists what was found, missed and extra. Ahmed only reads that list.
- The report is used for comparing, never as input to detection. Only the agreed limits may come from it, because they were agreed, not found. Rules are not tuned to match these three tests only.
- It passes if it finds the report's main problems, adds no more than a handful of false ones per run, and the baseline comes out mostly clean. An extra finding may be a real problem the report missed, so Ahmed judges those.
- If it fails, fix the detection first.
- In task 5, try Heimr on a synthetic JTL and note what it finds that Redthread doesn't.

**Phase 2: the whole front end**

7. Board types and op log format in `core`, with TypeScript types generated from them
8. Every screen and animation as designed ([frontend.md](frontend.md)), in Casebook, by keyboard alone, passing the accessibility check, and in low-effects mode too. Only login, upload and parse results are real; the rest runs on a fake backend. The plan settles where the arranging of cards runs, because only the browser knows how tall a card is.

**Settled in task 7.** The points from the [design](../design/HANDOFF.md#data-model). The rules are in [domain.md](domain.md) and the reasons in the [plan](plans/07-board-types.md#the-eight-points-from-the-design).

| Point | How it is stored | Also used by |
|---|---|---|
| Problem | A name and an optional place. Each card holds the ID of its problem. Created, renamed, moved and merged through ops. | 9, 10 |
| Position | Optional, relative to the problem, in whole board units | 8, 9 |
| Evidence spec | The kind of drawing, and a file with lines, columns and a time range, or a query on the run. Freehand strokes beside it. | 11, 16 |
| Evidence that takes no side | A third link, `about` | 9, 11 |
| Filled in by the AI | A mark on the sentence, the side, a link's reason and a problem's name: open, AI, algorithm or person. Time says where it comes from. A card lists its other fields that a person entered. | 11 |
| Recommendation status | Open, done or worked, the effort in words, and a list of values before and after | 11, 12 |
| Answer on a question | The text, who gave it and when. An AI's suggested answer is a normal suggestion. | 9, 11 |
| Report paragraph | Its text, its cards, the board position it was written from, and who edited it | 12 |
| Loose files | Evidence without links | 8 |
| "Check again" on a card | Not stored: a `contradicts` link is newer than the confirmation | 8, 11 |
| Time left out of the numbers | A run and a time range on a hypothesis or root cause | 10, 12 |
| Who may see a problem's name | A name is published like a card. Without a card you can see, the problem doesn't exist for you. | 9 |

The theme of each user isn't on the board, so it isn't settled here.

Two rules keep this phase from being thrown away:

- The fake backend uses the real schema and the real ops, so making a feature work means swapping one piece.
- It is fed by `testgen`, including a run with forty incidents and long names, not by ten tidy handmade cards.

Give this phase a fixed time limit and move on when it runs out. The limit is a date written in the work plan for task 8, and that plan can't be approved without it.

**Phase 3: make it work, one feature at a time**

9. Board stored for real: nodes, links, accept and deny, op log, visibility with `visible_to` in `core` and its leak test. Banishing and obliterating a project.
10. SLA checks, incidents and cascades onto the board
11. MCP server, including script gaps and reconcile
12. Red threads from confirmed chains, then the Markdown report. After it, Clean and Detective with the theme picker.
13. Full run on real data, using a JTL and JMX pair from a test whose problem is already known. Then the optional items.

Finish each feature end to end, tests included, before starting the next.

**v0 is done when:**

- The three real runs produce boards with the incidents Ahmed expects.
- All synthetic scenarios pass, including the clean run and the login cascade.
- A failed login shows as one symptom, not thirty.
- Claude Code can go from upload to report using only MCP.
- Confirming a chain draws a red thread, and the report follows it.
- Users log in with email and password, can see and revoke their sessions, and every action is recorded under the right person.
- The 200-card board meets the performance targets, and low-effects mode works.
- A viewer can't find a hidden item anywhere, and the client report never mentions one.
- It passes the multi-replica test.
- Every screen works in all three themes, by keyboard alone, and passes the accessibility check.
- `docker compose up` starts everything on a clean machine.

## Starting a task

One task at a time, in its own worktree. The prompt is the same each time:

> Do task <number> from `docs/tasks.md`. First read `CLAUDE.md` and the documents this task needs. Then write the work plan in `docs/plans/` from the template and stop. Don't touch any code until I approve it.
