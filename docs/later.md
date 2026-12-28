# Later

Known gaps left for later, one line each.

## Board

- **Undo after a colleague's change** (`web/src/board/`): when the newest step can't be undone because a colleague changed the same card, the older steps can't be undone either.
- **History of a card** (`crates/service/src/board.rs`): it reads every change of the board. With 3,200 changes that takes about 1.2 s.
- **A long text while the server restarts** (`web/src/api/boardApi.ts`): it is sent twice, and lost when both fail.
- **Fanned files** (`web/src/board/`): when a colleague removes a card while its files are fanned out, the page still counts them as fanned out.
- **Open boards in one browser** (`web/src/api/boardApi.ts`): each open board holds a connection. Over HTTP/1.1 a browser allows about six for each address, so a seventh tab waits.
- **A proxy in front of the server** (`crates/api/src/board.rs`): nginx may hold live updates back, because no header tells it not to.
- **Name of a problem** (`web/src/board/`): no screen makes it public, so clients see the problem without its name.
- **Renamed run** (`crates/service/src/campaigns.rs`): a new name for a run on a public card reaches the client at once, without anyone checking it again.
- **Role lost during a change** (`crates/service/src/board.rs`): the role is checked before the change waits for its turn, so one that already waits is still stored.
- **Card made private while someone writes about it** (`crates/service/src/talk.rs`): the message can end up on a card that its author no longer sees.
- **A proxy that answers 502** (`web/src/api/boardApi.ts`): the change is taken back with a sentence, and isn't sent again.

## Report

- **Publishing a cause** (`web/src/board/detail.ts`): the question before it doesn't name a thread that a client then sees across an internal hypothesis.
- **Limits without a cause** (`web/src/ui/ReportFileDialog.tsx`): the dialog counts what only the client can't see, and not the limits that nothing explains at all.

## Detection

- **An action that only ran in time that is left out** (`crates/analysis/src/slas.rs`): the page says that the results have nothing about it.
- **Static files inside a page** (`crates/ingest`): they are read with their page, but aren't counted, so nothing says which of them is slow or fails.
- **The time of each request in a long incident** (`analyze/print.rs`): only the time of the whole incident is printed, although each sign has its own.
- **The tail of an incident** (`are_one` in `incidents.rs`): it can become a second incident, because the two touch but don't overlap.
- **Two incidents for one problem** (`detected` in `incidents.rs`): this can happen because "lasts a whole level" is judged for each sign, before they are grouped.
- **Headlines and lists** (`analyze/print.rs`): a headline names no request, and the lists under it are long and in the order of the script.
- **"errors X%, Y% at best"** (`analyze/print.rs`): X is the worst 30 s of the incident, or a longer window for rare requests, and nothing says so.
- **A run that ends with a ramp-down** (`phases.rs`): its end can be called a climb or a step.
- **A short incident in a level** (`incidents.rs`): it hides that the same limit is broken for the whole level.
- **Rare failures spread over many requests** (`incidents.rs`): in a ramp-up, a few refused logins in each of several requests are no incident. They only show in the limits of that phase.
- **Failures with two or more fixed times** (`timeouts` in `incidents.rs`): "Cut off after" is only said when at least half of a request's failures took the same time.
- **When nearly everything fails** (`add_whole_levels` in `incidents.rs`): each user action over its limit is an incident, although one that covers the whole test says most of it.

## Run page

- **The chart of a very long run** (`points` in the result, `RunChart.tsx`): it has a point for every 10 s, also for empty ones, so a long run or files far apart send and draw a lot. Later the server should take wider steps for long runs.

## Upload and storage

- **An upload that starts together with an obliteration** (`crates/storage/src/obliterations.rs`): it can leave parts in S3 without a row. The bucket rule in the README removes them.
- **An admin who loses the role during an obliteration** (`crates/service/src/obliterating.rs`): they can still read whether it is done. The answer has no name and no content.
- **The obliterate dialog** (`web/src/ui/ObliterateDialog.tsx`): when the answer to its request gets lost, or the page is loaded again, it no longer says how far it is.
- **Days left of a banished project** (`web/src/ui/DeleteProject.tsx`): the dialog says 30 days, whatever `BANISHED_RETENTION_DAYS` says.

## Security

## Installation

- **The local dashboard** (`deploy/dev/grafana/redthread.json`): nobody has looked at it with real data yet. The open boxes of part 6 in `docs/plans/after-06-installation.md` say what to check, the names of the jobs in "Jobs" included.
- **Licence of the Rust standard library** (`web/scripts/notices.mjs`): it ships in the binary, and no tool lists it, so the licences file leaves it out.
- **Licences on another processor** (`web/scripts/notices.mjs`): the file always lists the packages for x86-64, also in an image built for ARM.

## AI agents

- **Numbers of the MCP server** (`grafana/mcp.json`): nothing loads this dashboard before the local Grafana is there, so its metric names were never tried.
- **A lost upload script** (`crates/mcp/src/setup.rs`): an agent can't get it again. It leaves the file out and announces a new one.
- **A tool call sent again after a lost answer** (`crates/mcp/src/suggest.rs`): it makes a second suggestion. An agent can also ask twice to publish the same card.
- **How sure an AI is, and what it rests on** (`web/src/board/ReviewBar.tsx`): neither shows while a suggestion is reviewed.
- **Why someone said no** (`web/src/board/`): the reason can't be added or changed later, from the history.
- **An open question about a script** (`web/src/board/`): the card shows neither its run nor its step in the script.
- **A request to publish the name of a problem** (`web/src/board/`): nobody can check such a name in the app, so the request can only be denied.
- **How long a request takes** (`web/src/board/AiTray.tsx`): the tray counts in seconds only, also after many minutes.

## Before the first client gets a login

- **The report page for a client**: a client gets the report as a file from an editor, and no page.
- **Checks of the client's file**: hidden words in an edited sentence, time without samples that nothing explains, and "all limits kept" beside a hidden cause.
- **What an agent writes for a client**: a token for public things that words the client's version, with its own leak test.
- **New routes** (`tests/leaks.rs`): they are in its list, without cases of their own for a client.
- **New tools with a token for public things** (`tests/leaks.rs`): the walk over the tools doesn't try them as a client. They read through `visible_to` like the others.
- **What the history says about an AI** (`crates/core/tests/board/`): the tests on random boards don't look at what a suggestion rests on, its model, how sure it is, and why it was denied.
- **Requests to an AI** (`tests/requests.rs`): never tried by a client, or with a token for public things.

## Possibilities

Found while checking how far the work is. None of this is planned or has to be done.

- **A drawing that an agent suggested** (`web/e2e/readings.spec.mjs`): the browser test adds the evidence as a person. It could also accept an agent's suggestion first.
- **Forty names on an incident card** (`web/e2e/`): screenshots show no overlap, but no browser test measures it.
- **The official MCP inspector** (`crates/mcp`): the server was never tried with it. It needs a download.
- **When Reconcile asks the AI again** (`crates/service/src/reconciling.rs`): only after a stop, and a request waits while no AI is connected. Neither has a test.
- **Take all of a Reconcile back** (`web/src/board/ReconcilePanel.tsx`): one button for it, which refuses after a colleague's decision. Undo works step by step.
- **A query over the memory limit** (`crates/analysis/`): only the time limit has a test.
- **New limits after the report was written** (`crates/service/src/reports.rs`): no test says that they mark the sentences about them.
- **Publishing from the report page** (`web/src/report/`): ticking a finding for the client there, with a dialog that names unchecked cards on the way.
- **A preview of the report file** (`web/src/report/`): the real file before it is downloaded.
- **A person answers a script gap** (`web/src/board/`): a dashed card in "For you", when no AI does.
- **A test for each skill** (`skills/`): a fresh agent with only that skill, compared with an expected board. The skills as MCP prompts belong to it.
- **A shorter heavy set** (`scripts/check.mjs`, `scripts/e2e.mjs`, `scripts/storage.mjs`): one server build for all checks, the storage tests, the two servers and the browser tests side by side, SeaweedFS only for a release, and the environments of several worktrees only when their files change.
- **The count of what obliterating deletes** (`crates/storage/src/obliterations.rs`): it leaves out requests to an AI. The rows themselves are deleted.
- **Two requests with the same name on a card** (`crates/service/src/incidents.rs`): both show the same value under "Over each whole run".
