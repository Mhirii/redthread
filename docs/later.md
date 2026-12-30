# Later

Known gaps left for later, one line each.

## Board

- **A new card without a selected one** (`web/src/board/BoardScreen.tsx`): it joins some problem on its own.
- **"Connect" that refuses at once** (`web/src/board/connect.ts`): seen on two cards before another one could be chosen. The reason isn't known.
- **A suggestion with several changes** (`web/src/board/ReviewBar.tsx`): only the first one shows while it is reviewed.
- **Search on the board** (`web/src/board/BoardScreen.tsx`): it dims the others, but doesn't count the matches or go to them before Enter.
- **Showing many cards to the client** (`web/src/report/ShowMany.tsx`): each card still has to be checked on its own, one after the other. The list opens from the report only, and "Make internal again" is gone with its message. When a colleague changes a card while the dialog is open, everything is refused without its name, or the new text goes out if they checked it too.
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
- **Taking away a link by hand** (`web/src/board/`): no button does it. When a hypothesis can't become the root cause because of a link, the board names the link, and only undo or an AI's suggestion removes it.
- **Error codes after a Reconcile** (`crates/core/src/board/reconcile.rs`): a card gets its new numbers, and keeps its first codes.

- **Load generator problems and Reconcile** (`crates/service/src/reconciling.rs`): only "Put on the board" makes their cards, and Reconcile neither adds nor updates them.
- **More than 1,000 different messages in a log** (`crates/ingest/src/log.rs`): names are only put together at the end, so with more than 1,000 user names the count of that message is too low, and what comes later only counts under the others.
- **A log that is read again in another timezone** (`crates/core/src/board/load_cards.rs`): its card keeps the old time.

## Report

- **Charts in the Markdown file** (`crates/report/`): it has tables only. They come with the zip.
- **A report without results** (`web/src/ui/ReportFileDialog.tsx`): it downloads without a word.
- **Incidents in the client's file** (`crates/report/src/results.rs`): it names them all, also those whose cards are internal.
- **Publishing a cause** (`web/src/board/detail.ts`): the question before it doesn't name a thread that a client then sees across an internal hypothesis.
- **Limits without a cause** (`web/src/ui/ReportFileDialog.tsx`): the dialog counts what only the client can't see, and not the limits that nothing explains at all.
- **Typing again before a sentence is saved** (`web/src/report/ReportParagraph.tsx`): the answer to the first save puts that text back, and what was typed in between is gone.
- **Two counts of failures in one report** (`crates/report/src/`): the summary counts requests, and the table of results counts user actions under the heading "Requests".

## Script

- **Scripts in files of their own** (`crates/script/src/uses.rs`): they are listed as gaps, but an answer about one isn't used.
- **Taking back an answer about a script** (`crates/service/src/script_gaps.rs`): it can be replaced, but not removed.
- **Replacing an answer** (`crates/service/src/script_gaps.rs`): only the run that is named is matched again, because the others have no gap any more.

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

- **What went wrong** (`web/src/ui/RunPage.tsx`): incidents only show once the run is on the board, or over MCP.
- **Limits without a script** (`crates/analysis/src/slas.rs`): none is checked, although the user actions are in the results.
- **Limits on steps that measure nothing** (`web/src/ui/`): each has a line "has limits, but nothing in the results", on every run.
- **Two counts of requests** (`web/src/ui/RunPage.tsx`): the one beside the file has the static files, the one in the figures doesn't, and nothing says so.
- **The day of a run** (`web/src/ui/`): the page and the list show when it was uploaded, not when it ran.
- **The name of a run** (`web/src/ui/guessRun.ts`): it comes from the file, so runs with the same file name have the same name.
- **"Baseline" as the kind of a run** (`crates/core`): it takes the place of "Load" or "Stress".
- **The chart of a very long run** (`points` in the result, `RunChart.tsx`): it has a point for every 10 s, also for empty ones, so a long run or files far apart send and draw a lot. Later the server should take wider steps for long runs.
- **Several requests that get slower together** (`crates/analysis/src/capacity.rs`): "How much it takes" names only the one that rose most, because the clue doesn't name the others.

## Upload and storage

- **Leaving the page right after choosing a file** (`web/src/state/uploads.ts`): the upload is cut off.
- **Pages during an analysis** (`crates/service/src/analyzing.rs`): with one computer for all, they took more than 3 s to load.
- **An upload that starts together with an obliteration** (`crates/storage/src/obliterations.rs`): it can leave parts in S3 without a row. The bucket rule in the README removes them.
- **An admin who loses the role during an obliteration** (`crates/service/src/obliterating.rs`): they can still read whether it is done. The answer has no name and no content.
- **The obliterate dialog** (`web/src/ui/ObliterateDialog.tsx`): when the answer to its request gets lost, or the page is loaded again, it no longer says how far it is.
- **Days left of a banished project** (`web/src/ui/DeleteProject.tsx`): the dialog says 30 days, whatever `BANISHED_RETENTION_DAYS` says.

## Queries

- **Lines far down a big JTL** (`crates/service/src/evidence.rs`): the file is read from its start, so lines behind the first few GB take longer than 30 s, and the card says that it takes too long.
- **Window functions over many rows** (`crates/analysis/src/query.rs`): one with a wide frame can compute for long without a pause. The caller gets the answer after 30 s, but the query keeps its place until that step is done.

## Security

## Installation

- **The local dashboard** (`deploy/dev/grafana/redthread.json`): nobody has looked at it with real data yet. The open boxes of part 6 in `docs/plans/after-06-installation.md` say what to check, the names of the jobs in "Jobs" included. On 28 December 2026 the image was too slow to load for that (894 MB).
- **Licence of the Rust standard library** (`web/scripts/notices.mjs`): it ships in the binary, and no tool lists it, so the licences file leaves it out.
- **Licences on another processor** (`web/scripts/notices.mjs`): the file always lists the packages for x86-64, also in an image built for ARM.

## AI agents

- **Long answers** (`crates/mcp/src/results.rs`): `list_incidents` can be 75 KB, mostly lists of what failed as a result.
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
- **Pictures as they came** (`crates/service/src/files.rs`): nothing checks or converts the content of a picture on the server. It is only sent as a download and drawn on a canvas.
- **Small pictures** (`web/src/board/`): a card fetches a screenshot in full, also for the stack under it.
- **The time from the picture itself** (`web/src/board/newFile.ts`): it only comes from the name of the file or from a person.
- **Text files as evidence** (`web/src/board/newFile.ts`): the real board takes pictures only.
- **A cause without text** (`crates/report/src/findings.rs`): when neither the cause nor its symptom has a text or a measured value, the report says "No cause is confirmed yet", although its summary names the cause.
- **Metrics** (`web/src/ui/MetricsBox.tsx`): choosing which curves show, units, one cursor for all charts, and queries on them.
- **Metrics from other tools** (`crates/ingest/src/metrics/`): from Dynatrace, values such as `< 0.001mCores`, which are left out. From Grafana, times with AM and PM, currencies, and bits or other units that change from row to row, whose values are left out.
- **A curve on a card about several runs** (`web/src/board/adding.ts`): the list has the curves of the first run only, also when the time comes from another one. Only an agent makes such cards.
- **A curve on a card** (`web/src/board/`): two curves in one drawing, a line for a limit, and choosing its time by hand.
- **Pictures nobody uses** (`crates/storage/src/files.rs`): one whose card was never saved, or was removed, stays until its project is deleted.
- **Hidden limit** (`crates/analysis/src/hidden_limit.rs`): what is full, how many requests run at once, a limit for each thread group, and a mark in the chart.
- **Where the time goes** (`crates/analysis/src/time_split.rs`): for user actions, during an incident, and whether a connection was kept.
- **What the slow ones share** (`crates/analysis/src/shares.rs`): new or kept connections, and two properties together.
- **Regular spikes** (`crates/analysis/src/rhythm.rs`): gaps under 30 s, two rhythms at once, rhythms in metrics, and marks in the chart.
- **Slow drift** (`crates/analysis/src/drift.rs`): falling times, drift of errors or metrics, and how long until a limit breaks.
- **Hypotheses from failures** (`crates/core/src/board/hypotheses.rs`): rules that a user writes, taking back a suggestion when the results change, one hypothesis for several symptoms, and problems from `jmeter.log`. A reworded title in the operator's text file makes a rule suggest again.
- **Metrics that moved, and full ones** (`web/src/ui/movedMetrics.ts`, `crates/core/src/board/full.rs`): another incident than the first, which metric moved first, the delay between two curves, the real limit of a pool, metrics that fall or are at 0, and the curve as evidence of the suggestion.
- **The end of a test** (`crates/analysis/src/phases.rs`): when the last user stays for more than a tenth of the highest level, the short levels before that are still steps, and the time between them a climb.
- **Noise floor** (`crates/analysis/src/baseline.rs`): repeated runs that a person marks as the same test, error rates, and the noise of the newer run.
- **Hypotheses from clues** (`crates/core/src/board/from_clues.rs`): a clue together with a full metric, rules for users and pods, one that overlaps a symptom for only a moment, and a symptom between two regular spikes, which gets "A scheduled job" too.
- **Users counted once** (`crates/analysis/src/load.rs`): several files that each hold the total of all, the same results uploaded twice, totals when each user stays under about 90 s, one file cut in two (it counts as two load generators), and pauses when two load generators share the names of their threads or when the results hide some requests.
- **Slides** (`crates/report/src/slides/`): the template of the team, PDF, a preview, charts for scenarios, before and after, speaker notes, editing the numbers of a chart in PowerPoint (needs an Excel file inside), hits and errors as lines, phases and marked times in the chart, log lines and tables as evidence, WebP screenshots, and published screenshots in the client's version.
- With many logins, "AI agents" and "Password" stand far down on the page "You". The list could show only the newest logins.
- The red curve of "The whole test" counts failed user actions, so a request outside of them is missing there. All failed requests over time would need another number in the result.
- `scripts/replicas.mjs` fails by chance at "a page moved to the other server" when both pages open on the server that stays. It should stop the server that a page is on.
- The report for a client gives the code of a failure without its message ("most often with 503"). The message could stand beside it, but some say "Internal", and `tests/reports.rs` refuses that word in a client's file.
- "Release after release": two requests with the same name in one thread group, without a user action around them, can't be told apart in its lines.
- `motion.spec.mjs`, "a new card lands", failed once in a full run and passed five times alone. A new card has a short time to land in, and on a busy computer it can pass before the card is drawn.
- An answer to a question on a card also shows as a whole in the message at the bottom of the board, and a long one covers half of it. The message could show the first sentence only.
- The page "You" is 29 px wider than a phone of 375 px, because of the row of themes.
- The report says "Not at 20 users" for a group of users that only ran at 40 and 60 users.
- Under an agent's answer on a card it always says "No source given", because `complete_request` has no field for one. The answer names its files in its text.
- The last answer of `analyze-test` is longer than the one page that the skill asks for, and once it said 14 files instead of 12. The count could come from `get_job_status`.
