# 12. Red threads and the report

Status: done. What was still open is in [a plan of its own](after-12-report-and-agent.md).

## Goal

An editor downloads a Markdown report for the client, written from confirmed causes and measurements, with nothing hidden in it. The report page of the demo works on real campaigns, and an agent can improve the wording.

## Overview

| # | Pull request | Swapped in `web/src/api/` | Waits for | Same time as |
|---|---|---|---|---|
| 1 | [Red threads on the server](#1-red-threads-on-the-server) | The board of a client | 9.9 | 2, 5 |
| 2 | [Numbers for the report](#2-numbers-for-the-report) | The generated result | 10.10 | 1, 5 |
| 3 | [The writer](#3-the-writer) | Nothing | 1, 2 | 5 |
| 4 | [The first file for a client](#4-the-first-file-for-a-client) | A new call | 3 | 5 |
| 5 | [What a paragraph keeps](#5-what-a-paragraph-keeps) | The generated types, and the fake | 9.3, 11.4 | 1 to 4 |
| 6 | [Write and update](#6-write-and-update) | Nothing | 4, 5, 9.5 | - |
| 7 | [Reading, editing and marks](#7-reading-editing-and-marks) | Nothing | 6 | - |
| 8 | [The real report page](#8-the-real-report-page) | `load`, `write`, `edit`, `keep` | 7, 8.9, 9.7 | 11 |
| 9 | [The client version](#9-the-client-version) | What 8.10 adds for it | 8, 8.10 | 11 |
| 10 | [Preview and checks](#10-preview-and-checks) | The preview of 8.10, and a new call | 9 | - |
| 11 | [Tools and skill for an agent](#11-tools-and-skill-for-an-agent) | Nothing | 7, all of task 11 | 8, 9 |

- "9.9" is pull request 9 of [task 9](09-board-storage.md), and so on for tasks 8, 10 and 11.
- **The first client report** comes from 1 to 4, in fixed sentences, before anything of it is stored.
- Those built at the same time share `routes.rs`, `en.json`, the generated types and the next migration number. Whoever merges second rebases.

## In scope

### 1. Red threads on the server

Touches `crates/core/src/board/` (new `threads.rs`), `crates/core/tests/`, `crates/service/src/board.rs`, `crates/api/`, `web/src/board/threads.ts`, `web/src/api/`, `tests/`.

- `threads(board)` in `core` gives the threads of [domain.md](../domain.md), computed and never stored. The rule is the one of `threads.ts`, also when private links close a circle.
- **A client** gets no `causes` links on the board. Beside the board, the answer and the stream hold one sorted list of pairs, "from" and "to". It has the public `causes` links, and for each thread whose cause and symptom the client sees, a pair across each internal step. Nothing tells the two apart. The browser draws threads from these pairs with the same `threads.ts`.
- What counts is the state that the client sees, so an unchecked edit changes nothing for them.
- **A thread over a private card** exists only for the owner of the card. The server never skips one.

Done when:

- [x] `core` and `threads.ts` give the same threads on random boards.
- [x] A client sees one thread from cause to symptom when the hypothesis between them is internal, and nothing in the answer or the history tells that there is one.
- [x] With an internal root cause, a client sees no red thread. A public link between two public cards still shows.
- [x] Making the root cause internal takes the thread off the client's open page.

### 2. Numbers for the report

Touches `crates/analysis/`, `crates/service/src/analyzing.rs`, `tests/`, generated types.

- The result of [10.2](10-incidents-on-the-board.md#2-the-analysis-job) gets, for the whole run and for each scenario: users, average, samples and errors for every 10 s. For each user action, each request, and all actions together: samples, errors, average, p90, p95, p99 and the limits it broke.
- **A scenario** is a main thread group of the script, known by its name, with its number of user actions and its share of the planned users. Without a script there is only the whole run.
- `counts` also keeps the active threads of the group. The version of our calculation goes up, so the hourly job analyzes older runs again.

Done when:

- [x] For every synthetic scenario, the averages of the chart, weighted by samples, equal those of the table, also with time left out.
- [x] In load only, each of the three thread groups has its own users and table.

### 3. The writer

Touches `crates/report/`, `web/src/text/en.json`, `tests/`.

A pure function. In go the board as the reader sees it, its threads, the runs with name, kind and dates, their results, the limits, a time zone, and the sentences of `en.json`. Out comes a list of sections with sentences, the cards they rest on, and tables. The internal version gets public and internal cards, and never a private one. The client version gets what a client sees, and leaves out a card that isn't confirmed any more, even if the client still sees its last checked state.

| Part | Fixed sentences |
|---|---|
| Summary | "We ran {n} tests between {from} and {to}." |
| | "All {n} checked actions stayed within the agreed limits." or "{k} of {n} checked actions broke an agreed limit: {names}." |
| | "{action} was furthest over: {metric} was {value}, and {limit} is allowed." |
| | "We found {n} causes: {titles}." Left out when there is none. |
| How we tested | "{run} ran on {date} from {start} to {end}, with up to {users} users." Then the limits, the calculation method with its version, and the table of scenarios |
| | The environment: an empty sentence without a card, until a person writes it. A file leaves it out while it is empty. |
| Results, per run and scenario | "From {start} to {end}, during {phase}, {signal} of {request} reached {value}. {limit} is allowed." At most three |
| | "{n} other requests failed as a result." |
| | "{request} became slower with more users, from about {users} on." |
| | "Compared with {baseline}, {action} was {percent}% slower." or "faster" |
| | "{action} had too few samples to judge." |
| | "The time from {start} to {end} is not included in these numbers." |
| Finding, one per confirmed cause | The title as heading. One paragraph for each confirmed card on its threads, from the symptom to the cause: value and limit for a symptom, or else the card's text. With several symptoms, the earliest leads, and one sentence names the others. |
| Recommendation, only for a confirmed cause in the report | The title as heading, the text, status, effort, which finding it fixes, and the values before and after if the card has them |

- A card without a text has no paragraph, because the heading already says it. Titles are never joined with "because", since they are not parts of a sentence.
- A broken limit without a confirmed cause gives number and limit, and nothing about why.
- The report names its time zone once.
- No sentence rests on evidence, or on a card that the reader can't see.

Done when:

- [x] Confirming the chain of the login cascade gives one finding, from the symptom to the cause. Reopening the cause takes it out of both versions.
- [x] With an internal hypothesis on the way, the client's finding goes from the symptom to the cause.
- [x] A marker in every open, ruled out, question, private and internal card is in no client version, and one in the first four in no internal version, on random boards.
- [x] Reports of a campaign with a cause, one without, and one without limits are kept as snapshots.

### 4. The first file for a client

Touches `crates/report/`, `crates/service/` (new `reports.rs`), `crates/api/`, `web/src/ui/` (`CampaignPage.tsx`), `web/src/api/`, `web/src/text/en.json`, `tests/`.

- `GET /api/campaigns/{id}/report.md`, for editors only, with the time zone of the browser and two choices: for us or for the client, every run or only what matters. **What matters** is a run that broke a limit, one that a finding names, and the baseline. For a client, that is the default.
- The file holds project, campaign, dates, sentences and tables, and no charts, IDs or links to the app. Characters that mean something in Markdown are escaped.
- **"Download report"** on the campaign page. Before a client's file, it says to the editor how many confirmed causes and broken limits are not explained in it, because the client can't see the cards.

Done when:

- [x] After publishing a confirmed chain on the board, a browser test downloads the client's file with it.
- [x] A viewer gets "not found". The leak test of task 9 also reads the client's file.

### 5. What a paragraph keeps

Touches `crates/core/` (`board/`, `tests/format/`), `crates/service/src/board.rs`, `crates/mcp/`, `web/src/board/apply.ts`, `web/src/api/fake/`, generated types.

- **`fixed`:** each paragraph also keeps the fixed sentence behind it, as it was when the text was written. It is part of the op and can be missing in older records.
- A person who writes exactly the fixed sentence gives the paragraph back: `edited_by` is empty again.
- **Only the report's own functions write paragraphs.** The route for changes and `propose_ops` refuse them, so nobody else can set `fixed`.
- A scenario in `Section::Results` is a name instead of an `ElementId`, which changes with every edit of the script. Old IDs are read as text.
- **Format 5,** with `tests/format/v5.jsonl`. It is read and written by the same release, as formats 3 and 4.

Done when:

- [x] Older format files still give their boards, and `apply.ts` gives the same as `core`.
- [x] Giving a paragraph back survives replay, undo and redo.
- [x] No algorithm and no AI can change what a person edited, on random boards.

### 6. Write and update

Moved to [part 1](after-12-report-and-agent.md#1-report-on-the-board) of the new plan.

### 7. Reading, editing and marks

Moved to [part 2](after-12-report-and-agent.md#2-edits-and-marks) of the new plan.

### 8. The real report page

Moved to [part 3](after-12-report-and-agent.md#3-report-page), [part 4](after-12-report-and-agent.md#4-numbers-on-the-page) and [part 5](after-12-report-and-agent.md#5-editing-on-the-page) of the new plan.

### 9. The client version

Moved to [part 6](after-12-report-and-agent.md#6-clients-text) of the new plan.

### 10. Preview and checks

Not planned. The possibilities are in [later.md](../later.md#before-the-first-client-gets-a-login).

### 11. Tools and skill for an agent

Moved to [part 10](after-12-report-and-agent.md#10-report-tools) and [part 11](after-12-report-and-agent.md#11-plugin) of the new plan.

## Out of scope

| Not here | Done in |
|---|---|
| A zip with charts, CSVs and the other files | 17 |
| PowerPoint and PDF | 20 |
| Themes | After 12 |
| "Shorter and simpler" on a paragraph | 21 |

## Tests

| Test | What it proves |
|---|---|
| Both versions on random boards, with markers | Nothing hidden or unproven gets into a report |
| Any series of edits and updates (property test) | A person's text is never lost |
| From files to the client's file, in the browser | The whole of v0 fits together |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates).

## Steps

One session: 1 to 11. Two sessions: 1 beside 2, then 5 beside 3 and 4, then 6 and 7, then 11 beside 8 and 9, and last 10.

## Risks and assumptions

- **Fixed sentences are dry.** They have to be right and complete. The wording is what an agent or a person improves.
- **A finding is as good as its cards.** A cause with only a title gives a finding with only a title.

### Docs to fix

| Where | Fix | PR |
|---|---|---|
| `domain.md` | A client gets pairs instead of `causes` links; threads over private cards; format 5; who writes paragraphs; `public_only` and run results | 1, 5, 11 |
| `pipeline.md` | What the result holds per scenario | 2 |
| `report.md` | A client gets a file; "what matters"; no charts in a single Markdown file; the time zone; when a sentence is marked; what the checks show | 4, 6, 7, 10 |
| `design/HANDOFF.md` | Markdown is one file in v0, and the zip comes later; reopening a cause takes its finding off the page | 4, 7 |
| `09-board-storage.md` | Viewers get no report paragraphs, also after this task | 4 |
| `mcp.md` | The two tools, and which token writes which version | 11 |
| `decisions.md` | The choices below | 1, 3, 4, 7, 10 |
| `tasks.md` | Status, and that task 12 also needs 11 | Whichever of 10 and 11 merges last |

## Decided for Ahmed

- **Viewers get no report in the app.** The editor downloads the client version and hands it over. `domain.md` gives viewers no run-wide data, and the report is full of it.
- **Markdown has tables and no charts,** although `decisions.md` wants a chart first. Charts come with the zip in task 17.
- **"Only what matters"** is a run with a broken limit or a finding, and the baseline. The documents don't define it.
- **Time left out is always named,** also when the client can't see why. `report.md` asks for it, and numbers without that sentence would mislead.
- **A client doesn't get the reason written on a `causes` link.** A pair across a hidden step has none, so it would give the step away.
- **A sentence is marked when what it says changes,** and not for every change of its card. Otherwise a corrected typing mistake would mark half the report.
- **An update replaces an agent's wording when the facts changed.** An agent only rewords: what the report says follows the board.
- **"Still true" makes the sentence the person's own.** The next update would change it otherwise.
- **The demo stays,** with its fake backend, although plan 8 wanted to delete it at the end. Its boards show and test what needs no server.
- **The app shows the facts next to the text, and a person finds the contradiction.** Without an AI, no rule understands free text.

## Evidence

**1. Red threads on the server.** Checked on 2026-12-28. The tests are in `crates/core/tests/board/threads.rs` and `tests/leaks.rs`.

| Criterion | How it was shown |
|---|---|
| The same threads in `core` and `threads.ts` | `thread-cases.jsonl`, written from random boards by `core` and read by `threads.test.ts` |
| A client sees one thread, and can't tell | `a_thread_across_an_internal_step_is_the_same_as_a_link`, and `a_client_cant_tell_a_thread_across_a_hidden_step` on the server |
| An internal root cause | `an_internal_root_cause_leaves_a_client_only_the_public_link` |
| It leaves an open page | `a_thread_leaves_an_open_page_with_its_root_cause` |

**2. Numbers for the report.** Checked on 2026-12-28. The tests are in `crates/analysis/tests/figures.rs`.

| Criterion | How it was shown |
|---|---|
| Chart and table agree | `the_chart_of_each_scenario_agrees_with_its_table`, also against plain sorting of the rows. `time_that_is_left_out_stays_in_the_chart_and_not_in_the_table` |
| The three thread groups of load only | The first of the two |

**3. The writer.** Checked on 2026-12-28. The tests are in `crates/report/tests/writer/`.

| Criterion | How it was shown |
|---|---|
| One finding until the cause is open again | `a_confirmed_chain_is_one_finding_until_its_cause_is_open_again` |
| Across an internal step | `a_client_gets_from_the_symptom_to_the_cause_across_an_internal_step` |
| Nothing hidden or unproven | `nothing_hidden_or_unproven_is_in_a_report`, on random boards |
| Snapshots | `reports_stay_as_they_were` |

**4. The first file for a client.** Checked on 2026-12-28. The tests are in `tests/reports.rs`, `tests/leaks.rs` and `web/e2e/report-file.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| The published chain is in the client's file | `a client's file holds the published chain and nothing else` |
| A viewer, and the leak test | `a_viewer_gets_no_report_and_bad_choices_are_refused` and `nothing_hidden_is_in_a_report` |

**Decided for Ahmed** while building 1 to 4:

- An internal link between two public cards was hidden on purpose, so a client gets no thread over it.
- The history of a client never mentions a link between cause and effect.
- Private cards are in no file, not even in that of their owner.
- A confirmed cause gets its finding also without a red thread.
- At most five actions are named in a sentence.
- Runs are compared only at the same load, with at most three sentences for each run.
- The table names its first line "All user actions", or "All requests" when there are none.

**5. What a paragraph keeps.** Checked on 2026-12-28. The tests are in `crates/core/tests/board/`.

| Criterion | How it was shown |
|---|---|
| Older format files | `format.rs`, and `cases.test.ts` in the browser |
| Giving a paragraph back | `properties.rs`, on random series with undo and redo |
| Nobody changes what a person edited | `only_a_person_changes_a_paragraph_that_a_person_edited`, on random boards. `only_the_report_writes_its_paragraphs` in `tests/suggesting.rs` |

**Decided for Ahmed** while building 5: anyone who can edit can give a paragraph back, not only whoever edited it.

## Noticed, not done
