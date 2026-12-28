# Tasks 14 to 16. Metrics, screenshots and JMeter logs

Status: approved

## Goal

The results say that the login got slow. What shows why usually lies in other files: the connections in use at that moment, a screenshot of a dashboard, or the log of the load generator. After these parts, a performance engineer adds such a file, sees it on the time of the run, and hangs it on a card.

## What is there

- Evidence can already hold a file, or a curve that names the columns of a file (`EvidenceContent`, `Source::File`). The board has the form for a file, pasting, and drawing on a picture. The report page shows evidence.
- **Not there:** the server takes JTL and JMX only. On a real board, adding a file is refused (`upload: notYet` in `boardApi.ts`), and a picture reads as "missing". From a file, only the lines of a JTL can be drawn.
- `testgen` writes a `metrics.csv` for every scenario: CPU, memory and connections every 10 s, in local time without a timezone. It writes no `jmeter.log`.

## The parts

Each is one pull request.

| # | Part | Afterwards, a performance engineer can | Task |
|---|---|---|---|
| 1 | [Metrics under the chart](#1-metrics-under-the-chart) | Upload a CSV and see that the connections ran out when the login got slow | 15 |
| 2 | [A curve on a card](#2-a-curve-on-a-card) | Hang that curve on the card as evidence | 15 |
| 3 | [Screenshots on a card](#3-screenshots-on-a-card) | Paste a screenshot onto a card and circle what matters | 16 |
| 4 | [The JMeter log](#4-the-jmeter-log) | See that the load generator ran out of memory at 14:31 | 14 |
| 5 | [Its problems on the board](#5-its-problems-on-the-board) | Have that as a card, with the lines of the log under it | 14 |

- **Side by side:** 1 and 3. Then 2 and 4. Then 5.
- **What they share:** 1, 3 and 4 each add one kind of file, so each touches `file.rs` in `core`, `files.rs` in `storage`, `service` and `api`, and the check on `files.kind` (a migration each). Whoever merges second takes the next number and keeps both kinds. 2 and 3 both change `evidence.rs` in `service`, `adding.ts` and `useAdding.tsx`, so 2 follows 3 if both are ready.
- **With the [themes](after-12-themes.md):** none of the parts changes `theme.css`, `board.css` or `Card.tsx`. New things use the tokens and components that are there, so they can be written at any time.
- **After the [try-out](after-tryout.md):** its part 2 changes `RunPage.tsx`, `CardPanel.tsx` and `incidents.rs` in `core`, and its part 5 `RunPage.tsx` and `uploads.ts`. So 1, 2, 4 and 5 start from a `main` that has them.
- **A new kind of file** never starts the matching or analysis of a run again, and neither waits for it. Today every finished file does both (`files.rs`, `reading.rs`, `scripts.rs` and `analyses.rs` in `storage`), and whatever isn't a JMX is read as a JTL (`reading.rs` in `service`).

## In scope

### 1. Metrics under the chart

**In:** a `.csv`, plain or as `.gz` or `.zip`, is a file of metrics. The first column whose values are times is its time, and each column of numbers is a curve. The browser sends its timezone with the file. It counts when the times have none, and the box "Guessed for you" says so and offers UTC. The file is read when the page asks for it, down to at most 500 values for each curve, with the highest value of each stretch kept. The run page has a box "Metrics" under the phases: a low chart for each curve, with the same start, end and phases as the run's chart. The first eight show, and a line says how many more there are. **Out:** choosing which curves show, queries on metrics, other layouts such as one row for each metric, units, a shared cursor, curves on top of the run's chart, and correlation. **Files:** `crates/ingest/src/metrics.rs` (new), `crates/core/src/` (`file.rs`, `reading.rs`), a migration, `crates/storage/src/` (`files.rs`, `reading.rs`, `scripts.rs`, `analyses.rs`), `crates/service/src/` (`files.rs`, `reading.rs`, `metrics.rs` new), `crates/api/src/` (`files.rs`, `routes.rs`), `web/src/state/uploads.ts`, `web/src/ui/` (`MetricsBox.tsx` new, `RunPage.tsx`, `RunChart.tsx`, `RunFileRow.tsx`, `GuessedForYou.tsx`, `guessRun.ts`), `web/src/api/`, `en.json`, `tests/`, `scripts/e2e.mjs` (the scenario with the full connection pool), `web/e2e/metrics.spec.mjs` (new). **Done when:**

- [ ] The `metrics.csv` of `testgen` gives its three curves with the right first, last and highest values (`crates/ingest/tests/metrics.rs`).
- [ ] After uploading the one with the full connection pool, the run page shows three charts with the start and end of the run's chart, and the connections stay at their highest value to the end (`metrics.spec.mjs`).
- [ ] The version of the run's analysis is the same after the CSV as before (`tests/`).
- [ ] With the browser one hour ahead of UTC, the curves lie on the run, and choosing UTC in "Guessed for you" moves them by an hour (`metrics.spec.mjs`).
- [ ] A CSV without a time column is refused with a sentence that says so, and one that holds JMeter results says to name it `.jtl` (`crates/ingest/tests/metrics.rs`).

### 2. A curve on a card

**In:** in an opened card with a run, "Add a curve" lists the curves of the run's metrics. The one that is chosen shows in the form for files that exists, with the time of the card and five minutes before and after it, or the whole run when the card has no time. Saving hangs it on the card with its side and sentence. Before that, the form draws it from the answer that the run page uses too. The evidence names the file, the column and the time, and the server reads the values. An AI agent can suggest the same, and finds the names of the columns with the files of a run. **Out:** two curves in one drawing, a limit line, choosing the time by hand, and starting from the run page. **Files:** `crates/service/src/evidence.rs`, `crates/mcp/src/` (`setup.rs`, `suggest.rs`), `web/src/api/`, `web/src/board/` (`CardPanel.tsx`, `adding.ts`, `useAdding.tsx`, `FileDialog.tsx`), `en.json`, `tests/`, `web/e2e/evidence.spec.mjs` (new). **Done when:**

- [ ] On a real board, "Add a curve" with the connections hangs a file on the card, and it still shows the curve after a reload (`evidence.spec.mjs`).
- [ ] The server's curve holds only values inside the time that the evidence names (`tests/`).
- [ ] The report page shows the curve beside that card (`evidence.spec.mjs`).
- [ ] An agent's suggestion with a file and a column draws the same curve, and one with an unknown column is refused with the names there are (`tests/`).

### 3. Screenshots on a card

**In:** on a real board, a PNG, JPEG or WebP of up to 10 MB can be dropped on a card, pasted, or chosen in it. The form that exists asks for its side, sentence and time, and lets one draw on it. The file belongs to the run of the card, or to the newest run when the card has none. The page fetches it with the login and draws it on a canvas, as it does before the upload, so the content security policy stays as it is. The run page doesn't list it. What only the built-in AI can answer ("find a card", "let the AI decide") isn't offered on a real board, and nothing asks for it after an upload, which would end in an error today. A side left open stays open. A picture counts as read as soon as it is there, and no job starts. **Out:** text files as evidence, moving the time from the picture itself, a small version for the stack, changing the picture, and pictures in the Markdown report. **Files:** `crates/core/src/file.rs`, a migration, `crates/storage/src/files.rs`, `crates/service/src/` (`files.rs`, `evidence.rs`, `drawings.rs` for the answer "picture"), `crates/api/src/` (`files.rs`, `evidence.rs`), `web/src/api/` (`boardApi.ts`, `evidence.ts`, `sendFile.ts`), `web/src/board/` (`newFile.ts`, `adding.ts`, `useAdding.tsx`, `FileDialog.tsx`, `LooseFiles.tsx`), `en.json`, `tests/`, `web/e2e/evidence.spec.mjs`. **Done when:**

- [x] A picture pasted on an opened card hangs under it, and a second person sees it after a reload, with what was drawn on it (`evidence.spec.mjs`).
- [x] Removing it and undoing that brings it back with its picture (`evidence.spec.mjs`).
- [x] The report page shows it beside its card (`evidence.spec.mjs`).
- [x] After a picture, the list of the run's files and the version of its analysis are the same as before (`tests/`).
- [x] A text file dropped on a real board is refused with a sentence that says which files it takes (`evidence.spec.mjs`).

### 4. The JMeter log

**In:** a `.log`, plain or packed, is a log of JMeter. Its warnings and errors are grouped by their text without numbers, each with how often, the first and last time, and its first line. Three problems of the load generator are recognized: out of memory, no free ports or files left, and a remote load generator that was lost. The run page has a box "Load generator" with these first, then the most frequent groups. It says "Nothing wrong in the log" when there is nothing. Values that the script page hides are hidden here too. The timezone works as in part 1. **Out:** garbage collection logs, threads that never started, the clocks of several load generators, a search in the log, and other logs, such as the application's. **Files:** `crates/ingest/src/log.rs` (new), `crates/core/src/` (`file.rs`, `reading.rs`), a migration, `crates/storage/src/` (as in part 1), `crates/service/src/` (`files.rs`, `reading.rs`), `crates/api/src/files.rs`, `web/src/ui/` (`LogBox.tsx` new, `RunPage.tsx`, `RunFileRow.tsx`, `GuessedForYou.tsx`, `guessRun.ts`), `en.json`, made-up logs in `crates/ingest/tests/`, `web/e2e/jmeter-log.spec.mjs` (new). **Done when:**

- [ ] A made-up log with an `OutOfMemoryError` gives that problem with its time, and one with only normal lines gives none (`crates/ingest/tests/log.rs`).
- [ ] The same warning a hundred times with other numbers is one group with a count of 100 (same place).
- [ ] After the upload, the run page names the problem and its time (`jmeter-log.spec.mjs`).
- [ ] For a line with `?token=abc`, no group and no first line holds `abc` (`crates/ingest/tests/log.rs`).

### 5. Its problems on the board

**In:** "Put on the board" also gives each of the three problems a card: a symptom such as "The load generator ran out of memory", internal, with its time, in a problem of its own. Up to 20 lines of the log hang under it as evidence. For that, an algorithm may add evidence from a file, and link it to its own symptom, which the rules refuse today. When it overlaps the time of another symptom of the run, the opened card of that symptom says "The load generator had a problem at the same time" and links to it. The second time adds nothing. **Out:** leaving the time out of the numbers by itself, links that the app draws, and cards for ordinary warnings. **Files:** `crates/core/src/board/` (`incidents.rs`, `who.rs`), a migration for `incident_cards.signal`, `crates/service/src/` (`incidents.rs`, `findings.rs`, `evidence.rs`), `crates/storage/src/`, `web/src/board/` (`detail.ts`, `CardPanel.tsx`), `en.json`, `tests/incidents.rs`, `web/e2e/jmeter-log.spec.mjs`. **Done when:**

- [ ] A run with a log that has an `OutOfMemoryError` gets one card for it, with its lines as evidence, and none when it is done again (`tests/incidents.rs`).
- [ ] The opened card shows the lines of the log, the one with the error in red (`jmeter-log.spec.mjs`).
- [ ] The opened card of a slow login at the same time names the load generator's problem, and that of a symptom at another time doesn't (`jmeter-log.spec.mjs`).

## Decided for Ahmed

- **Metrics are read from the file each time,** not kept in tables. They are small, and nothing queries them yet. A CSV can be 50 MB at most.
- **A chart for each curve,** because CPU, memory and connections have different scales.
- **Metrics hang on a card from the card,** where the form for files is, not from the run page.
- **Pictures aren't converted on the server.** [pipeline.md](../pipeline.md) asks for it. They are only served as downloads and drawn on a canvas. It becomes a line in `docs/later.md`.
- **The app doesn't leave time out by itself** when the load generator had a problem. A person can, on a hypothesis.

## Checks

`just check` and the browser tests in Chromium run on the Mac before each pull request is opened. The rest runs once, after the last part.

## Docs to fix

`pipeline.md` (which files are taken, metrics, what is read from a JMeter log, pictures), `domain.md` (evidence from metrics and pictures), `mcp.md` (part 2), `later.md` (what is in "Out" and useful), `tasks.md` (status).
