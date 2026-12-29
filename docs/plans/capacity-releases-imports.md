# How much it takes, release after release, and files from Grafana

Parts D, E and F, for `main` d495ff1f. Each takes at most 2 hours from start to merge.

## D. How much can it take?

**Goal:** one answer for each run: the highest load at which its limits were still kept and nothing was wrong until the end, and what broke first above it. It only says what was measured.

**What someone sees**, as one line under the big sentence of the run page:

```
Checkout breaks its limits from 14:20, at 1,000 users.
Kept its limits up to 800 users and 46 requests/s. At 1,000 users, Checkout went over.
```

| What was measured | Run page and report | Campaign table |
|---|---|---|
| Kept at 800, over a limit at 1,000 | Kept its limits up to 800 users and 46 requests/s. At 1,000 users, Checkout and 2 more went over. | Up to 800 users |
| Kept at 800, an incident until the end at 1,000 | Kept its limits up to 800 users and 46 requests/s. At 1,000 users, Search was slow or failing until the end. | Up to 800 users |
| Kept at every load | Kept its limits at 500 users and 31 requests/s, the highest load that was held. It may take more. | At least 500 users |
| Not kept at the lowest load, or at the only one | Not at 500 users: Checkout went over. No lower load was held. | Not at 500 users |
| Kept again at a higher load | … At 600 users the limits were kept again, so it may not be the number of users. | without this sentence |
| No limits | Without limits, nobody can say how much it takes. The highest load that was held was 500 users and 31 requests/s. | – |
| Nobody can say | Nobody can say how much it takes, because {no load was held long enough / the results don't say how many users there were / there is no script / too few samples / the load generator itself had problems}. | – |

**Rules**

1. Only **levels** count: the phases `Steady` and `Step`, with the users, figures and verdicts that the result already has for each. Ramp-ups and climbs are never the answer. Edges that a person moved and time left out count as everywhere.
2. A run without a level gets a `Steady` phase from `near_the_peak`, but nobody stayed there. The guess of the phases says whether it found a real level (`levels.is_empty()` in `phases.rs`), and without one there is no answer.
3. Levels count up to the last one within 5% of the most users. What comes on the way down isn't asked, because it can still suffer from before. Then they are looked at from the fewest users to the most. Levels with the same users, give or take 5%, are one load, as bad as the worst of them and with the fewest users of them.
4. A load is
   - **over** when any limit of its phase is `Broken`,
   - **not steady** when an incident of the course `Shift`, about errors, limits or response times, reaches its end, or a `Drift` clue lies in it. Incidents that lie for more than half in time left out don't count,
   - **kept** when neither is so, at least one limit is `Kept`, and no more limits are `TooFew` or without samples than are kept,
   - otherwise unknown, and skipped.
5. The answer is the last kept load before the first one that is over or not steady. A higher one never raises it.
6. **What broke** there: the elements over a limit, the one furthest over first. That is the order of `times_over` in `result.rs`, which has to take the check of a phase instead of the whole run. Without a broken limit, the elements of the incident or the clue. One name, then "and 2 more". Drift says "got slower until the end".
7. **Requests per second:** all requests of the level, without user actions, divided by its length. Without rows of requests, the sentence leaves it out.
8. When limits couldn't be judged at the load of the answer, the run page and the report add "2 limits couldn't be checked there."
9. **The load generator:** `own_failures_decide` gives no answer, and neither does a problem in the log that `trustOf.ts` calls strong. The result doesn't know the log. So the page and the table ask `trustOf.ts`, and `reports.rs` asks `load_problems` with the same exception for `out_of_ports`. Fewer users than planned change nothing, because what was measured still holds.
10. When the hidden limit in `clues` begins at or below the answer, the run page adds "From 600 users on, more users only waited longer." The report has no clues, so it doesn't say this.

"Steady" means that nothing was detected. Drift is only looked for on the longest level, from 15 minutes on. The sentences therefore say "kept its limits", and never "stable" or "safe".

**How**

- `crates/analysis/src/capacity.rs`: one function without I/O over phases, verdicts, incidents and clues. `Run::result` calls it last.
- `AnalysisResult` gets `capacity: Option<Capacity>` with a default, and `CALCULATION` goes to 20, so stored runs are worked out again. Until then the line is missing.
- The sentences stand once in `en.json`, under `results.capacity`. `web/src/ui/capacity.ts` and `crates/report/src/capacity.rs` fill them.
- The report says it in the summary, right after the sentence of each run, in both versions. The table has it as its first row, "How much it takes".
- When time gets short, rule 10 goes first, then rule 8.

**Out:** a forecast, a number between two loads, the users at which it broke during a climb, numbers for each scenario, a setting, a mark in the chart, a slide of its own, MCP, comparing the answers of runs.

**Criteria**

- [x] Loads of 200, 400, 600 and 800 users where the last breaks a limit say "up to 600 users", the requests per second of that level, and the action that went over at 800.
- [x] One level that keeps all limits says "the highest load that was held" and "It may take more".
- [x] One level that breaks a limit says "Not at", and names no load that was kept.
- [x] Nothing names a load that it takes without limits, without a level, without users in the results, or when the load generator's problems decide.
- [x] A level that keeps its limits, with a detected incident until its end or a drift clue, isn't the answer.
- [x] Over at 400 and kept at 600 says "up to 200", and that 600 was kept again. 100, 500 and 100 users, with the last one over, says "at 500 users, the highest load that was held".
- [x] The run page, the campaign table and both versions of the report give the same load for one run, also with "out of memory" in its log.
- [x] Pictures of the page and the table in light, dark and at 375 px, where the page doesn't scroll to the side.

**Tests:** made-up phases in `capacity.rs`, one for each row above. One stepped run from `testgen` (`LoadOnly`) through `Run::result`, with a limit that only its last step breaks. One test for the words in `web/` and one in the report.

**Files:** new `crates/analysis/src/capacity.rs`, `web/src/ui/capacity.ts`, `crates/report/src/capacity.rs`. Changed `crates/core/src/analysis.rs`, `crates/analysis/src/{lib,phases,result}.rs`, `crates/report/src/{lib,runs,words}.rs`, `crates/service/src/{incidents,reports}.rs`, `web/src/ui/{RunPage,RunsTable}.tsx`, `web/src/ui/trustOf.ts`, `web/src/text/en.json`, the generated types, `docs/{pipeline,report}.md`.

**Decided:** the sentence says "kept its limits up to" instead of "up to", because nothing between two loads was measured. A run whose lowest load fails says "Not at 500 users" and not "less than", because nobody tried less.

## E. Release after release

**Goal:** see how the same test went from one release to the next, and notice what gets slower step by step although no single step says so.

**What someone sees**, as a section of the project page, under the campaigns:

```
Release after release

800 users, 5 runs from 3 March to 2 June
Checkout gets slower step by step: 410, 440, 480, 520, 570 ms. That is 39% since 3 March.
No step from one run to the next was both 20% and 20 ms or more.

Checkout    570 ms   ──────╱──╱──╱
Search      120 ms   ─────────────
Login        95 ms   ───╲─────────
                     3 Mar  1 Apr  20 Apr  12 May  2 Jun
                     2.0    2.1    2.2     2.3     2.4
```

The names below are links to the runs. Pointing at one, or reaching it with the keyboard, says its campaign, its time, and "The script changed since the run before" when it did.

**Rules**

1. **What is drawn** is the median of the samples that worked, in the level with the most users of each run, the last one of several. The `Summary` that is already stored for every run holds it, so no rows are read. Time left out stays out.
2. **The same test:** two runs are one when
   - at least 80% of the outermost user actions of each have the same path of names in the other. Without user actions, the requests count. The script file may differ, because it changes with most releases,
   - and the users of that level differ by at most 10%.

   A run without a script has no elements in its summary, and is never the same test as another.
3. The newest run of the project begins a group, and every run that is the same test as it joins. The newest of the rest begins the next one. A group shows from 3 runs on, with its newest 12. The two groups with the newest runs show, one under the other.
4. **The order** is when the first phase began, not when the run was made or its files came. Runs that began at the same time go by campaign and number.
5. **A line** for each outermost user action with 200 samples that worked (`COMPARED_SAMPLES`) in at least 3 of the runs. A run without it leaves a gap. The one with the largest change from its first to its last value, in percent, comes first. Ten are shown, then "and 6 more".
6. **Slower step by step** goes by the newest 4 or more runs in a row that have the action, as many as fit, when
   - no step from one run to the next is both 20% and 20 ms or more (`WORSE_TIMES`, `WORSE`),
   - the last value is 20% and 20 ms or more above the first,
   - the rise is at least twice the noise floor of the action (`alone`), the larger one of the first and the last run,
   - three quarters of the steps go up, the last one among them, and none is more than half of the rise.

   When neither run knows its noise floor, the sentence adds "How far it moves on its own isn't known."
7. At most three actions get a sentence, the largest share first, then "and 4 more". When there are at least 3 lines and 80% of them do it, one sentence stands for all: "Nearly every action gets slower step by step, a typical one by 24% since 3 March."
8. A sentence never says why. When the script changed on the way, it adds "The script changed in between."
9. Without a group, the section says "Three runs of the same test show here how it changes from release to release." Runs that are being analyzed, or whose summary can't be read any more, are left out, and a line says how many.

**How**

- `crates/analysis/src/releases.rs`: groups, lines and what gets slower, from summaries and without I/O.
- `Service::releases(context, project)`, for editors only (`hide_unless_editor`), and `GET /api/projects/{id}/releases`. It reads the summaries of the newest 60 runs of the project from Postgres, with the scripts that `Reference` keeps beside them.
- `web/src/ui/Releases.tsx` draws one small line for each action, with the runs at equal distances and each line from 0 to its own highest value.
- When time gets short, the second group goes first, then the sentence for nearly every action.

**Out:** p90 and error rates, limits and the answer of part D in the lines, a field for the release (the names of runs and campaigns say it), choosing runs by hand, a page of its own, the report, MCP, other projects, runs without a script.

**Criteria**

- [ ] Five runs of one test in three campaigns stand in the order in which they ran, also when they were uploaded in another one.
- [ ] A run with twice the users, and one with other user actions, aren't in the group.
- [ ] A script with new IDs and one more request stays in the group, and its run says that the script changed.
- [ ] 410, 440, 480, 520, 570 ms gives the sentence with 39%. 410, 415, 405, 412, 570 and 410, 480, 560, 640, 600 give none.
- [ ] The same five with a noise floor of 25% give none, and without one they say that it isn't known.
- [ ] A project with two runs shows the sentence of rule 9.
- [ ] A viewer gets "not found" from the route and doesn't see the section.
- [ ] Pictures in light, dark and at 375 px, where the page doesn't scroll to the side.

**Tests:** summaries made by hand in `releases.rs` for rules 2 to 7. One service test with three small runs of `testgen`. The new route in the list of routes and roles.

**Files:** new `crates/analysis/src/releases.rs`, `crates/service/src/releases.rs`, `crates/api/src/releases.rs`, `web/src/ui/Releases.tsx`. Changed `crates/analysis/src/{lib,baseline}.rs`, `crates/service/src/{lib,analyzing}.rs`, `crates/storage/src/analyses.rs`, `crates/api/src/routes.rs`, `web/src/ui/ProjectPage.tsx`, `web/src/api/`, `web/src/text/en.json`, the generated types, `docs/{pipeline,architecture}.md`.

## F. Files exported from Grafana

**Goal:** the CSV that Grafana saves gives the same curves as its panel, without editing it. Today a panel with units, which is how Grafana saves by default, loses its curves or is refused.

**Verified on 29 December 2026** in the documentation of the [panel inspector](https://grafana.com/docs/grafana/latest/visualizations/panels-visualizations/panel-inspector/) and in Grafana's source: [`csv.ts`](https://github.com/grafana/grafana/blob/main/packages/grafana-data/src/utils/csv.ts), [`download.ts`](https://github.com/grafana/grafana/blob/main/public/app/features/inspector/utils/download.ts), [`InspectDataTab.tsx`](https://github.com/grafana/grafana/blob/main/public/app/features/dashboard-scene/inspect/InspectDataTab.tsx) and the [units](https://github.com/grafana/grafana/tree/main/packages/grafana-data/src/valueFormats). The formats come from reading the code. No file was exported.

| What Grafana saves | Read today |
|---|---|
| Names in quotes, `\r\n`, and `,` or `;` by the language of the browser | yes |
| "Formatted data" off: times in milliseconds, bare numbers | yes |
| "Formatted data" on, **the default**: `2026-03-03 09:00:00`, and values with their unit such as `12.3%`, `1.20 GiB` or `250 ms`, which can change from row to row | no |
| "Series joined by time": a column for each series, empty where one has no value | yes, without units |
| "Download for Excel": UTF-16 with tabs. `csv.ts` can also begin a file with `sep=,` | the first yes, the second no |
| One row for each value, with the series in a column of text, as the data of a table can be | no, all series run into one curve |

**Dynatrace isn't planned.** Its documentation says that a tile or a section of a notebook can be saved as "CSV" or "CSV (raw)" ([notebooks](https://docs.dynatrace.com/docs/analyze-explore-automate/dashboards-and-notebooks/notebooks)), but not which columns the file has, nor how it writes the values of a time series. It gets a line in `docs/later.md`: needs one real exported file.

**What someone sees:** the curves in the metrics box of the run, as today, named "CPU (%)", "Heap (MiB)" or "web-1". There is nothing to choose.

**Rules**

1. A first line that is only `sep=` and one character names the separator, and is skipped.
2. **Units:** a value may be a number, an optional space and a unit. Each series is turned into one unit, which goes behind its name:

   | Units | Turned into |
   |---|---|
   | `%` | % |
   | `ns µs ms s min hour day` | ms |
   | `B KiB MiB GiB TiB` and `B kB MB GB TB` | MiB |
| the same with `/s` | MiB/s |
   | none, `K Mil Bil Tri` | the bare number, nothing behind the name |
   | any other one, such as `req/s` or `°C` | itself |

   The first value with a unit decides for its series. A later value with a unit of another kind counts as empty, and so does one without a unit, except 0. Series without any unit stay as they are today.
3. **One row for each value:** when a column of text has some text twice in the lines that detection looks at, a first pass goes through the whole file. If one time comes twice with different texts, each combination of texts is a series. Otherwise the text is ignored, as today. A series is named after the texts that differ, joined by " / ", with the name of the number column behind it when there are several.
4. A file with more than 50 such series is refused: "The file has more than 50 series. Show fewer in the panel and export it again."
5. The rest stays: the browser's timezone counts for times without one, the order of day and month is asked when it isn't clear, and JMeter results are refused.

**How:** `metrics::read` calls `open` a second time on the same input for the first pass, which `Remote` allows. Rows with series give their value in the place of their series, and `None` for the others. `curves` in the service already takes rows that get longer.

When time gets short, `sep=` goes first. One row for each value stays, because it was asked for.

**Out:** Dynatrace, Grafana's JSON, logs and traces, times with AM and PM, "2 hours ago", currencies, bits and other units that change from row to row (the values that differ are empty, a line in `docs/later.md`), several panels at once, choosing series, any connection, address or token.

**Criteria**

- [ ] Default exports with `%`, with `MiB` and `GiB` mixed, and with `ms` and `s` mixed give the right values, and the unit in the name.
- [ ] "Series joined by time" with units and gaps gives one curve for each series, and no value in a gap.
- [ ] The same numbers as plain CSV, with `;` and decimal commas, with `sep=,`, and as UTF-16 with tabs give the same curves.
- [ ] One row for each value with two hosts gives two curves named after them, sorted by host, with over 200 rows for the first one, and sorted by time.
- [ ] Two metrics in such a file, one in `%` and one in `MiB`, each keep their own unit.
- [ ] A column "status" whose text changes over time still leaves one curve for each number column.
- [ ] The existing tests of the metrics pass unchanged.

**Tests:** files written by hand in `crates/ingest/tests/metrics.rs` after the table above, with made-up names and numbers. One goes through the service to its curves.

**Files:** new `crates/ingest/src/metrics/{units,series}.rs`. Changed `crates/ingest/src/{metrics,error}.rs`, `crates/service/src/reading.rs` and `crates/core/src/reading.rs` for the new refusal, its generated type, `web/src/ui/run.test.tsx`, `web/src/text/en.json`, `docs/{pipeline,later}.md`.

## What may collide

| Between | Where | What to do |
|---|---|---|
| D and E | `analysis/src/lib.rs`, `en.json`, `docs/pipeline.md`, generated types | One session writes them one after the other. E doesn't need D's result, only its commit below. |
| D or E and F | `en.json`, `docs/pipeline.md`, `docs/later.md` | Each stays in its own part of the file: D `results.capacity`, E `campaigns.releases`, F the refusals. Whoever merges second rebases. |
| D or E and F | `web/src/generated/` | F changes only `reading/Refusal.ts`, D and E don't. Never merge these by hand, write them again. |
| D and F | `crates/service/src/` | None: D changes `incidents.rs` and `reports.rs`, F `reading.rs`. |

Only D raises `CALCULATION`. E and F change no stored result and need no migration.

## Decided without asking

- **E** draws medians and not p90, because the noise floor and the comparison go by the median too.
- **E** takes "above the noise floor" as what the comparison with a baseline would report, 20% and 20 ms. The noise floor within one run is often only a few percent, and two whole runs usually differ by more. It counts for the rise as a whole.
- **E** measures the noise floor on the longest level of a run, which can be another one than the one it draws.
- **E** says two runs are the same test by their user actions and users, and not by the file of the script.
- **F** turns sizes with `kB` and `KiB` into MiB, so that curves can be compared.
- The limits of 80%, 10%, 3 and 4 runs, and 50 series were never tried on real runs.
