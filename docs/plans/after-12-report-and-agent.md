# After 12. The report in the app, and an agent that writes it

Status: approved

## Goal

Someone who has to deliver a performance report writes it, corrects it and downloads it in the app, and an AI agent can take a test from its files to that report. This is what tasks [11](11-mcp-server.md) and [12](12-red-threads-and-report.md) left open, in small parts, each one pull request. The order is by use to that person.

## The parts

| # | Part | Afterwards, a performance engineer can | Needs | Was |
|---|---|---|---|---|
| 1 | [Report on the board](#1-report-on-the-board) | Nothing new on screen: the report is stored, and an update keeps what a person wrote | - | 12.6 |
| 2 | [Edits and marks](#2-edits-and-marks) | Download a file with the corrected sentences (corrected over the API until 5) | 1 | 12.7 |
| 3 | [Report page](#3-report-page) | Write the report from the board, read it there, and see the evidence behind a sentence | 2 | 12.8 |
| 4 | [Numbers on the page](#4-numbers-on-the-page) | See the charts and tables of each run between the sentences | 3 | 12.8 |
| 5 | [Editing on the page](#5-editing-on-the-page) | Correct a sentence, and see which ones are out of date | 4 | 12.8 |
| 6 | [Client's text](#6-clients-text) | Read and correct the text that the client gets | 5 | 12.9 |
| 7 | [Drawings](#7-drawings) | See the curve, the bars or the log lines on evidence, not only its title | - | 11.5 |
| 8 | [Reconcile on the server](#8-reconcile-on-the-server) | Let an agent bring a new run's results to the board | - | 11.7 |
| 9 | [Reconcile panel](#9-reconcile-panel) | Drop a second run and see what it changed on the board | 7, 8 | 11.8 |
| 10 | [Report tools](#10-report-tools) | Let an agent write the report and improve its sentences | 2 | 12.11 |
| 11 | [Plugin](#11-plugin) | Give an agent the files and get a board and a report | 3, 7, 8, 10 | 11.11, 12.11 |
| 12 | [Script gaps](#12-script-gaps) | Get one incident instead of thirty, when a script hides where its login token comes from | - | 11.10 |

- **At the same time:** 1 to 6 (the report), 7 to 9 (the board) and 12 (the script) share no files of their own. 10 fits beside 3 to 6. Inside a row, one follows the other. Only 7 and 8 can be written side by side.
- All of them add lines to the same lists: `routes.rs`, `lib.rs`, `crates/mcp/src/tools.rs`, `endpoints.ts`, `en.json`, `tests/routes.rs`, `tests/leaks.rs` and the next migration number. Whoever merges second rebases.
- **Two tracks:** A writes 1, 2, 3, 4, 5, then 6. B writes 7, 8, 9, 10, then 11. Part 12 comes last, for whichever is free first.
- **Already written, on this Mac only:** 1 (branch `parts/report-update`, unfinished, with tests on the server), 7 (branch `parts/queries`, with tests on the server and in the browser) and 8 (`reconcile.patch` in the shared notes, folder `unfinished-on-0e6b60f`, with tests of its rules only). From `parts/queries`, take over only what the part changed: the rest is older than `main`.
- **The details behind each part,** such as the limits of a query, are in the old text: `git show 5af32ac:docs/plans/11-mcp-server.md`, and the same for plan 12. Where the two differ, this plan counts.
- **Checks:** `just check` and the browser tests in Chromium run on the Mac before each pull request is opened. The storage tests, those with several servers and the worktrees run once, after the last part.
- **Decided for Ahmed:** part 6 was put off until a client gets a login. It is here because the client's text is what gets delivered, and it opens nothing for clients. Everything else works without it.

## In scope

### 1. Report on the board

**In:** `POST /api/campaigns/{id}/report` writes one version of the report as paragraphs, or updates it, as one step for undo. The time zone of the first time stays. **Out:** changing a sentence, the page, and the file, which stays as it is. **Files:** `crates/report/src/paragraphs.rs`, `reports.rs` in `service`, `api` and `storage`, a migration, `tests/reports.rs`. **Done when these tests in `tests/reports.rs` pass:**

- [x] An update leaves a sentence that a person edited as it is.
- [x] A second update without new facts writes nothing.
- [x] One undo gives the report from before the update.

### 2. Edits and marks

**In:** a route that gives the report with its marks, and one that stores a person's sentence, gives it back to the writer, or says "still true". A sentence is marked when the writer would say something else now. The file takes the stored sentences, or the writer's when nothing is stored. **Out:** the page, and a list of edited sentences that show nowhere any more. **Files:** `reports.rs` in `service` and `api`, `crates/report/`, `tests/reports.rs`. **Done when these tests in `tests/reports.rs` pass:**

- [x] An edited sentence is in the downloaded file.
- [x] A changed measured value marks the sentence that names it, and no other.
- [x] A finding whose cause was reopened is not in the file, without an update before.
- [x] A new card before an edited sentence on the thread leaves the text at its own card.

### 3. Report page

**In:** "Write report" on the real board, and `/campaigns/{id}/report` with the look of the demo: summary, how we tested, findings and recommendations as sentences, with their evidence and the limits without a cause beside them. The download button of today stands on it. The route of part 2 gets what the page needs for this. **Out:** charts, tables, editing, the client's version, slides, PowerPoint and PDF. **Files:** `reports.rs` in `service` and `api`, a new file in `web/src/routes/`, `web/src/report/`, `web/src/api/`, the button on the board's route, `en.json`, a new `web/e2e/report-page.spec.mjs`. **Done when the new browser test shows, on the login cascade:**

- [x] "Write report" on the board opens a page with the login as a finding.
- [x] Pressing the sentence of that finding shows its evidence beside it.

### 4. Numbers on the page

**In:** the chart and the table of each run and scenario, the three numbers under the title, and the outline. **Out:** a before and after of the fixes. Each run is compared with the baseline, as in the file. **Files:** `reports.rs` in `service` and `api`, `crates/report/`, `web/src/report/` (`Results.tsx`, `Outline.tsx`), `web/src/api/`, `web/e2e/report-page.spec.mjs`. **Done when the browser test shows:**

- [x] The table of a run has the same values as the downloaded file.
- [x] Each run has a chart with its response times.
- [x] The accessibility check finds nothing on the page.

### 5. Editing on the page

**In:** changing a sentence, "Back to the written text", "Still true", the marks, and "Update" when there is something new. **Out:** "Shorter and simpler" (task 21). **Files:** `web/src/report/`, `web/src/api/`, `en.json`, `web/e2e/report-page.spec.mjs`. **Done when the browser test shows:**

- [x] An edited sentence is still there after a reload and after "Update".
- [x] After a card's measured value changes, its sentence is marked, and "Still true" takes the mark away.
- [x] After a second run, the page offers "Update", and the update adds that run.

### 6. Client's text

**In:** the switch to the client's version on the page, with sentences and edits of its own, and dashed lines for hidden findings and recommendations, seen only by the editor. The route names these for the editor. Publishing stays on the board, as today. **Out:** publishing from the page, warnings about hidden words, and a login for clients. **Files:** `reports.rs` in `service` and `api`, `web/src/report/`, `web/src/api/`, `en.json`, `web/e2e/report-page.spec.mjs`. **Done when the browser test shows:**

- [x] A confirmed finding that isn't published is a dashed line on the page, and isn't in the client's file.
- [x] Once published on the board, and after "Update", it is in the client's file.
- [x] A sentence edited in the client's version is unchanged in ours.

### 7. Drawings

**In:** evidence on the real board draws a curve, bars, a heat map, values or log lines, from a file or a query. The tool `query_run` answers read-only SQL on one run. **Out:** a new kind of drawing. **Files:** those of `parts/queries`, mainly `crates/analysis/`, `evidence.rs`, `drawings.rs` and `questions.rs` in `crates/service/src/`, `crates/mcp/src/queries.rs`, the settings in `bins/redthread/src/`, `web/src/api/`, `EvidenceFile.tsx`, `tests/queries.rs`, `web/e2e/readings.spec.mjs`. **Done when:**

- [x] `readings.spec.mjs` shows each of the five kinds on a card.
- [x] `readings.spec.mjs` shows a sentence on the card when its query is wrong.
- [x] `an_agent_only_reads_the_run_it_names` passes.

### 8. Reconcile on the server

**In:** one function behind the route and the tool `reconcile`. New incidents and numbers go straight on the board. "The same again" and "this incident is gone" come as suggestions. It also gives the facts, such as "inside the limit now", and leaves one request for the AI. **Out:** the panel, and taking everything back at once. **Files:** `crates/core/src/board/` (`reconcile.rs`, `incidents.rs`), `reconciling.rs` in `service` and `mcp`, `crates/api/src/board.rs`, `crates/storage/src/reconciles.rs`, a migration, a new `tests/reconciling.rs`. **Done when these tests pass:**

- [x] On the server: the clean run after the login cascade gives "inside the limit now" and changes no card.
- [x] On the server: a run with the same problem gives one suggestion that it is the same again.
- [x] On the server: a second Reconcile without new results writes nothing.
- [x] In `core`: new numbers go on the card, and what a person wrote stays (`new_numbers_go_on_the_card_and_what_a_person_wrote_stays`).

### 9. Reconcile panel

**In:** the button on the real board with the number of runs that have something new, the facts, and the suggestions one by one with "Accept the rest". **Out:** "Take it all back", which the real board doesn't show. Undo works step by step, as everywhere. **Files:** `web/src/board/` (`ReconcilePanel.tsx`, `BoardScreen.tsx`, `jobs.ts`), `web/src/api/` with its fake (what is new becomes a list of runs), `reconciling.rs` in `service`, `requests.rs` in `api`, `en.json`, a new `web/e2e/reconcile.spec.mjs`. **Done when the new browser test shows:**

- [x] After a clean second run, the button says that one run is new, and no longer after Reconcile.
- [x] The panel then lists the login as inside its limit now.
- [x] In a second campaign, whose second run has the same problem, accepting the suggestion draws its link.

### 10. Report tools

**In:** `get_report_context` gives the paragraphs with their cards, the results, and limits without a cause. `save_report` writes or updates the report, and takes better wording for a paragraph. Both are for our version only. **Out:** the client's version by an agent, and new paragraphs. **Files:** a new `crates/mcp/src/reports.rs`, `crates/service/src/reports.rs`, `tests/mcp.rs`, `tests/leaks.rs`, `docs/mcp.md`. **Done when these tests pass:**

- [x] An agent writes the report and rewords a sentence, and the file has its wording.
- [x] Rewording a sentence that a person edited is refused with a sentence that says why.
- [x] A token for public things gets neither tool.

### 11. Plugin

**In:** `skills/` as a plugin with the MCP connection and four skills: `redthread`, `investigate-run`, `compare-campaign`, `write-report`, as [mcp.md](../mcp.md#skills) describes them. **Out:** a script that tests each skill, the skills as MCP prompts, `fill-script-gaps` (part 12). **Files:** `skills/`, `README.md`. **Done when a fresh agent with only the plugin and the files of the login cascade has, only through MCP:**

- [x] A board with the failed login as a suggested cause, which a person then confirms in the app.
- [x] A report on the page of part 3 with that cause as a finding.
- [x] After a clean second run and `reconcile`, an answer to the person that the login is inside its limit now.

### 12. Script gaps

**In:** `get_script_model`, `list_script_gaps`, and `resolve_script_gap`, which says what an unclear script reads and sets. The answer is kept per project by the hash of the script, and starts matching again. The skill `fill-script-gaps`. **Out:** a question to a person on the board, and answers on the script page. **Files:** `crates/script/`, `crates/service/src/matching.rs`, `crates/storage/`, a migration, a new `crates/mcp/src/scripts.rs`, `crates/testgen/`, `skills/`, a new `tests/script_gaps.rs`. **Done when these tests pass, on a new scenario that hides where the login token is set:**

- [x] `list_script_gaps` names that one script with its step.
- [x] After one answer, the incident of the run names only the login, with the other steps as its consequences. Before, it blamed every step. *(It never was one incident for each step, because failures at the same time are grouped.)*
- [x] A second run with the same script has no gap.

## Dropped criteria

Tests that are already written for them stay. The rest is one line each in [later.md](../later.md#possibilities).

| From | Dropped | Why |
|---|---|---|
| 11.8 | Taking everything back at once, and refusing it after a colleague's decision | Undo works step by step |
| 11.10 | A dashed card asks a person | An agent answers, or the incidents stay apart as today |
| 11.11 | A test for each skill, and a list of places where the agent got stuck | One walk from files to report instead |
| 11.5, 11.7, 12.6 | A query over a limit; when the AI is asked again, that a request waits without one, and random boards; two updates at once on two servers | Rare |
| 12.7 | New limits mark their sentences | Limits are set before the report is written |
| 12.9 | Ticking findings on the page; the dialog that names unchecked cards | Publishing on the board does the same |
| 12.10 | All three: hidden words and gaps, "all limits kept", preview | Reading the client's text on the page comes first |
| 12.11 | An agent that words the client's version, and its leak test | After the first client gets a login |

## Evidence

## Noticed, not done
