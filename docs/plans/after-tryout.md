# After the try-out. What stopped a performance engineer with real files

Status: approved

## Goal

Someone with the files of a finished test gets from them to a report they would send, without an AI and without writing it again by hand. A try-out with real files showed five things that stop them. Here they are described with the made-up login cascade.

## The parts

They are in the order of what stops people most. Each is one pull request.

| # | Part | Afterwards, a performance engineer can | Track |
|---|---|---|---|
| 1 | [Root cause by hand](#1-root-cause-by-hand) | Make "The token is missing" the root cause and link what fixes it | Board |
| 2 | [Error codes on the card](#2-error-codes-on-the-card) | See that the login fails with 500 and the steps after it with 401, and which failures the load generator made itself | Board |
| 3 | [A report one can deliver](#3-a-report-one-can-deliver) | Send a file that says for each run how it went and what changed | Report |
| 4 | [Fewer problems on the board](#4-fewer-problems-on-the-board) | Read "The login is slow" once, and not once for each scenario | Board |
| 5 | [Small things](#5-small-things) | Get from the files to the board without stumbling | Whichever is free, last |

- **At the same time:** 3 can be written beside 1, 2 and 4: they share only `en.json` and generated types. 5 comes last, because it changes `BoardScreen.tsx` as 1 does, and `RunPage.tsx` as 2 does. 1, 2 and 4 follow each other, because 2 and 4 both change `incidents.rs` in `core`, and 1 and 2 both the panel of a card.
- **With [after 12](after-12-report-and-agent.md):** 3 comes before its parts 3 and 4, because it changes the sentences and tables that the report page shows. 2 and 4 come before its part 8, which writes the same cards.

## In scope

### 1. Root cause by hand

**In:** the button "This is the root cause" on an open or confirmed hypothesis. One press gives it that role, confirms it and marks it as read, as one step for undo. A recommendation is then linked to it as today, by dragging or with "Connect". On a hypothesis, the refusal says what to press first. The server refuses the new role while another hypothesis or a change is linked as its cause: the board then says which link has to go first. **Out:** a root cause in "New card", and changing it back into a hypothesis. **Files:** `web/src/board/` (`CardPanel.tsx`, `BoardScreen.tsx`, `connect.ts`), `en.json`, `web/e2e/real-board.spec.mjs`. **Done when `real-board.spec.mjs` shows, without an AI:**

- [x] One press on an open hypothesis that is linked to a symptom gives a confirmed root cause, and the red thread appears.
- [x] A recommendation can be linked to it with "Connect", and the downloaded report has it under its cause.
- [x] The same press on a confirmed hypothesis works too, and one undo gives it back, confirmed.
- [x] Linking a recommendation to a hypothesis says that it has to be the root cause first.

### 2. Error codes on the card

**In:** for each problem that is about failures, the codes with their counts, the most frequent message of each code, and "Cut off after 30 s" where the analysis found it. The card shows the most frequent code of what failed first, and the opened card shows all, those of the steps that failed because of it apart. The message isn't kept today, so the rows get a column for it. Above the figures of a run, a notice says how many failures the load generator made itself: those with `BindException` or `OutOfMemoryError` as their code. The calculation gets a new version, so older runs are calculated again by themselves. If it gets long, the notice becomes a second pull request. **Out:** the files `jmeter.log` (task 14), codes on cards that are on a board already, and codes in the report. **Files:** `crates/analysis/src/` (`tables.rs`, `rows.rs`, `incidents.rs`, `baseline.rs`, `result.rs`), `crates/core/src/` (`analysis.rs`, `board/node.rs`, `board/incidents.rs`, `board/mod.rs` and `board/format.rs` for the new format), `crates/testgen/`, `web/src/board/` (`look.ts`, `Card.tsx`, `detail.ts`, `PanelEvidence.tsx`), `web/src/ui/RunPage.tsx`, `en.json`, `tests/incidents.rs`, `web/e2e/run-results.spec.mjs`. **Done when:**

- [x] The incident of the login cascade has code 500 with the number of failed logins, and 401 with the number of requests that failed because of it (`crates/analysis/tests/incidents.rs`).
- [x] Its card on the board shows 500, and the opened card shows both codes with message and count (`run-results.spec.mjs`).
- [x] A login that gives up after 30 s has "Cut off after 30 s" on its opened card (`run-results.spec.mjs`).
- [x] A made-up run with `BindException` has a notice with as many failures as the file has rows with that code, and the login cascade has none (`run-results.spec.mjs`).

### 3. A report one can deliver

**In:** in the summary, one line for each run: how many user actions kept their limits, and the share of failed requests. After it, what changed from each run to the next: failed requests, actions over a limit, and the users of both when they differ. The client's tables have user actions only, or requests when a run has no user actions. Sentences about time give the time and no phase. The dialog lists the runs with a tick for each, those of today's choice ticked at first. So the call behind the dialog also gives the runs, with that choice for each version, and the file is asked for with the IDs in one text. **Out:** charts in the file, other sentences, and the incidents of cards that the client doesn't see. **Files:** `crates/report/src/` (`summary.rs`, `results.rs`, `facts.rs`, `words.rs`) with its tests, `reports.rs` in `service` and `api`, `web/src/ui/` (`ReportFileDialog.tsx`, `DownloadReport.tsx`), `endpoints.ts`, `en.json`, `docs/report.md`, `web/e2e/report-file.spec.mjs`. **Done when:**

- [x] The report of a login cascade and a clean run after it has one line for each run, with its kept limits and failed requests (`crates/report/tests/writer/`).
- [x] It says that failed requests fell, with both values (same place).
- [x] The client's file has no row for a single request, and ours has (same place).
- [x] No sentence in either file names a phase (same place).
- [x] A run without a tick in the dialog isn't in the file (`report-file.spec.mjs`).

### 4. Fewer problems on the board

**In:** incidents of the same kind go into one problem when their user action or request has the same name without its number, whatever the scenario. A number in front is left out however it is written, such as `S02_03_Login` and `S04-03 - Login`; today only one way of writing it is known. Each keeps its own card: only the choice of the problem changes, not how a card is found again. A problem without a confirmed cause or an open idea says "Not explained yet". **Out:** merging problems that are on a board already, and grouping different steps by a guess. **Files:** `crates/core/src/board/incidents.rs` with its tests, `crates/testgen/` (a second scenario with the same login), `web/src/board/look.ts`, `en.json`, `web/e2e/board.spec.mjs`. **Done when:**

- [x] A slow login in two scenarios gives one problem with two cards (`crates/core/tests/board/incidents.rs`).
- [x] A slow login and a slow search give two problems (same place).
- [x] A slow login in a later run goes into the same problem, also from the other scenario (same place).
- [x] A problem with only symptoms says "Not explained yet", and one with a confirmed cause names the cause (`real-board.spec.mjs`).

### 5. Small things

**In:** six fixes, and nothing else around them. The browser looks into a `.zip` and announces `results.zip` as `results.jtl.zip`, which the server takes already. **Out:** a `.zip` with several files in it, and the same for an agent's upload. **Files:** `web/src/ui/` (`limitFields.ts`, `RunPage.tsx`, `usePageTitle.ts`, `DropArea.tsx`, `PhasesBox.tsx`), `web/src/state/uploads.ts`, `web/src/board/` (`BoardScreen.tsx`, `NewCard.tsx`), `en.json`, `web/e2e/` (`limits`, `new-run`, `real-board`, `run-results`). **Done when:**

- [x] "5 s" and "5000" as a limit save the same value (`limitFields.test.ts`).
- [x] A new run opens with its name in sight, at 1280 by 800 (`new-run.spec.mjs`).
- [x] `results.zip` with one JTL in it is uploaded and read (`new-run.spec.mjs`).
- [x] The board's header names the campaign, and "New card" with a card of the first run selected has the first run chosen (`real-board.spec.mjs`).
- [x] The title of the phase table names its user action, such as "Phases of Login" (`run-results.spec.mjs`).

## Checks

`just check` and the browser tests in Chromium run on the Mac before each pull request is opened. The rest runs once, after the last part.

## Decided for Ahmed

- **One press makes a root cause,** also of an open hypothesis. Two buttons after each other would say the same thing twice.
- **A phase table for the whole run** would need new figures for each phase. Its title now says what it is about.
- **Codes only go on new cards.** Cards on a board belong to people, and Reconcile will bring them new numbers.
