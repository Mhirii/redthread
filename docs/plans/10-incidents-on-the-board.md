# 10. Incidents, cascades and SLAs on the board

Status: approved

## Goal

Someone drops the files of a test, sets the limits once, and sees real numbers. One click puts every incident on the board as one card, with the failures it explains stacked under it. No AI is needed.

## Overview

| # | Pull request | Swapped in `web/src/api/` | Waits for | Same time as |
|---|---|---|---|---|
| 1 | [Limits of a campaign](#1-limits-of-a-campaign) | `Sla`, and two new calls | 5.7, 8.8 | 2, 5 |
| 2 | [The analysis job](#2-the-analysis-job) | Nothing | 5.5 | 1, 5 |
| 3 | [Verdict and incidents](#3-verdict-and-incidents) | Nothing | 1, 2, 5.8 | 5 |
| 4 | [The run page with real numbers](#4-the-run-page-with-real-numbers) | `RunResults`, and a new `analysisQuery` | 3 | 5, 6 |
| 5 | [What a symptom holds](#5-what-a-symptom-holds) | `elements` in `CampaignBoard` goes | 9.2 | 1 to 4 |
| 6 | [Incidents become cards](#6-incidents-become-cards) | Nothing | 3, 5, 9.3 | 4, 8, 9 |
| 7 | [The button and the cards](#7-the-button-and-the-cards) | A new call | 4, 6, 9.6 | 8, 9, 10 |
| 8 | [Against the baseline](#8-against-the-baseline) | Nothing | 4, 5.9 | 6, 7 |
| 9 | [Moving phases](#9-moving-phases) | Two new calls | 4 | 6, 7 |
| 10 | [Time left out](#10-time-left-out) | Nothing | 6, 8, 9.5 | 7 |

- "5.7" is pull request 7 of [task 5](05-reality-check.md). In the same way, 8 is [task 8](08-front-end.md) and 9 is [task 9](09-board-storage.md). `script-page` of task 6 is merged before 1.
- **The first real card** comes from 1, 2, 3, 5 and 6, through the API. 4 and 7 make it a click.
- Those built at the same time share `routes.rs`, `en.json`, the generated types and the next migration number. Whoever merges second rebases.

## In scope

### 1. Limits of a campaign

Touches `crates/storage/` (a migration, `campaigns.rs`), `crates/service/src/campaigns.rs`, `crates/api/`, `web/src/ui/` (`SlaBox.tsx`, `CampaignPage.tsx`, `RunPage.tsx`, `measured.ts`), `web/src/api/`, `web/src/text/en.json`, `tests/`.

- `campaigns` gets the SLA rules of `crates/core/src/analysis.rs` as JSON, where they were copied from, whether a person confirmed them, and the calculation method. Only `default` exists, so there is nothing to choose yet.
- A new campaign copies the rules of the project's newest campaign that has some. Until a person confirms them, they count as not set.
- `PUT /api/campaigns/{id}/sla` saves them. `POST /api/campaigns/{id}/sla/read` turns the YAML of [pipeline.md](../pipeline.md) into rules without saving, so that the form shows them first.
- `SlaBox` is split into the form and the bars. The form stands on both pages, and takes other percentiles and limits for single actions. An empty field isn't checked, and one limit is enough. The bars need measured actions, so they come with 4.

Done when:

- [x] A new campaign shows the limits of the last one and its name. After one click they count.
- [x] The YAML example of `pipeline.md` fills the form. A wrong file gives a sentence with the line, and changes nothing.
- [x] An editor can change limits, and a viewer can't.

### 2. The analysis job

Touches `crates/storage/` (a migration, `queue.rs`, `scripts.rs`, new `analyses.rs`), `crates/service/src/` (new `analyzing.rs`, `matching.rs`), `crates/analysis/`, `crates/api/`, `bins/redthread/`, `grafana/`, `scripts/` (`benchmark.mjs`, `replicas.mjs`), `tests/`.

- A job `analyze_run` with the key `analyze {run}`, and a table `analyses` built like `script_results`: state, version, starts, the version of our calculation, and the S3 keys.
- **When it starts.** `ask_analysis(run)` raises the version and adds the job. It is called in the same transaction by `files_changed`, also without a script, and wherever matching ends: finished, failed, dropped or given up. The job does nothing while a file is being read or matched, because it is asked again after that.
- **First the rows.** It reads the JTLs as task 5 does, and stores `rows`, `needs` and `counts` under `{project}/rows/{run}/{version}/`, sent from disk in parts. It can stop between two parts. A second start of the same version writes over what the first one left.
- **Then the result,** one JSON under `{project}/analyses/{run}/`: phases, figures, and users and p90 for every 10 s of the main action. That is the one with the most samples, and from 3 on the one that breaks its limit most, if any does.
- Rows and results that no analysis needs any more are deleted, as for script results.
- **Without a script,** or with one that can't be used, rows are grouped by label, and the result says so. With two possible main scripts it waits, and the page already asks.
- **One analysis at a time** for the whole installation, through a named queue. So uploads always have a worker.
- **DataFusion** gets a small runtime of its own, off the async threads, and `QUERY_MEMORY_MB` (512) and `QUERY_DISK_GB` (20) from the config.
- `GET /api/runs/{id}/analysis` gives the state and the result, for editors, like the run itself.
- **Metrics and traces:** job time and one trace from the upload on, as for the other jobs, and DataFusion's memory, with a panel on the dashboard if "After 6" is in.

Done when:

- [x] For every scenario of `testgen`, uploading its files through the API gives the phases of its expected file, and the figures that plain sorting of its rows gives. A JTL alone gives figures too.
- [x] Two files that finish at the same moment, a script that fails, and one that is left out each end with a result.
- [ ] A worker killed in the middle: the analysis finishes on another one, and S3 holds one set of rows.
- [x] While ten analyses wait, a new file starts being read.
- [ ] The benchmark prints the time from the last file read to the result.

### 3. Verdict and incidents

Touches `crates/storage/src/` (`analyses.rs`, `campaigns.rs`), `crates/service/src/analyzing.rs`, `tests/`.

- With confirmed limits, the result also has the verdict, and the incidents with their consequences. Without them, it stops after the figures.
- **What starts it again,** in the same transaction. A result that comes too late is thrown away, as for script results.

| What changed | Which runs | Rows again |
|---|---|---|
| Files, their settings, the main script, a label or dependency that a person corrected | This one | Yes |
| The limits | All of the campaign | No |
| Our calculation, after an update. The hourly job looks for results of an older version, and for runs with a read JTL that were never analyzed. | Those | Yes |

Done when:

- [x] For every scenario except regression and load only, which need 5.9, the broken limits and incidents are those of its expected file.
- [x] A test for each line of the table: the right runs are analyzed again, and no others.
- [x] Changing the limits twice quickly gives one result, with the second limits.
- [x] The hourly job leaves alone a run without a JTL and one that failed.

### 4. The run page with real numbers

Touches `web/src/ui/` (`RunPage.tsx`, `ReadyRun.tsx`, `PhasesBox.tsx`, `RunChart.tsx`, `SlaBox.tsx`, `Stats.tsx`, `measured.ts`), `web/src/api/`, `web/src/text/en.json`, `web/gallery/results.tsx`, `web/e2e/`.

- Task 8's `ReadyRun` is split. The results part (numbers, phases, limits, comparison) takes the generated type and callbacks, and both pages use it. The page around it stays separate, because the real one has real files.
- **The browser never averages a percentile.** Figures and verdict come from the server. `numbersOf` and `against` move into the demo's `fake/newRun.ts`, which has no server.
- **Phases** are a list with kind, start, end and figures. A stress test has several steps, so they get numbers, "Step 2, 800 users". Their edges can't be moved until 9.
- "Too few to say" is shown as that, and a failure rate without consequences stands next to the full one.
- Guesses stay as they are on the real page (`GuessedForYou.tsx`).

Done when:

- [x] The login cascade and a test with three steps, uploaded in the browser, show the numbers of their expected files.
- [x] The page says that it is analyzing, that limits are missing, or that it failed. It shows what is ready meanwhile, and the rest without a reload.
- [x] The accessibility check finds nothing, and the demo's tests pass.

### 5. What a symptom holds

Touches `crates/core/` (`board/node.rs`, `tests/format/`), `crates/testgen/src/board.rs`, `web/src/board/` (`detail.ts`, `NewCard.tsx`, `PanelEvidence.tsx`, `Fan.tsx`, `apply.ts`), `web/src/api/`, generated types.

- **`Symptom`** gets `phases` (kind and window) and `affected`, the names of the requests and user actions.
- **`Measured`** gets the value without consequences, and what is normal when no limit was broken.
- **`Consequence`** gets its name and the number of skipped samples. Its `element` can be empty, because a request without a script has none.
- The names are on the card, so `elements` goes, and the names of a hidden card can't reach a client.
- **Format 3,** with `tests/format/v3.jsonl`. Older records are read with these fields empty, and written as before.

Done when:

- [x] `v1.jsonl` and `v2.jsonl` still give their boards, and `apply.ts` gives the same as `core`.
- [x] `visible_to` keeps the new fields of hidden cards from a client, with the marker test of 9.2.
- [x] The demo looks as before.

### 6. Incidents become cards

Touches `crates/core/src/board/` (new `incidents.rs`), `crates/storage/` (a migration), `crates/service/src/board.rs`, `crates/api/`, `web/src/text/en.json`, `tests/`.

`POST /api/runs/{id}/board` adds the incidents of the newest result as one batch, so one undo takes them back. The actor is the algorithm, started by the person who clicked.

- **One incident is one symptom,** internal, with a title from a sentence in `en.json`, such as "Login fails". Long names are shortened. Links, evidence and causes are never added.
- **Its problem** is the one that holds a symptom with the same request and signal, if the person can see it. Otherwise it is a new one, without a place.
- **The small line** gets the values of all runs of the campaign that are analyzed.
- **A second click adds only what has no card yet.** A table keeps card, run, path of names, signal and window. An incident belongs to the card with the same path and signal, and the longest shared time. Existing cards are left as they are: updating them is Reconcile, in task 11.
- A missing card comes back only if the newest batch that removed it is an undo.
- The answer says how many cards are new. It never counts a card that this person can't see.

Done when:

- [x] The login cascade gives one symptom, with exactly the elements in `consequences` and `failed_containers` of its expected file.
- [x] Forty slow requests give one card with forty names.
- [x] A second click writes no record. After new limits, it adds the new incidents and changes no card.
- [x] A removed card stays away. One that went with an undo of the click comes back. This is tested in `core`, because the route for undo comes with 9.5.
- [x] Two people clicking at once on two servers get each incident once.

### 7. The button and the cards

Touches `web/src/board/` (`detail.ts`, `look.ts`, `CardPanel.tsx`), `web/src/ui/RunPage.tsx`, `web/src/api/`, `web/src/text/en.json`, `web/e2e/`.

- "Put it on the board" waits for a finished analysis, confirmed limits and undecided files, and says which. Afterwards it opens the board. The two sentences that say that nothing changes until Reconcile are corrected: new cards are added, existing ones stay.
- **On the card and in the panel:** "Found by Redthread" instead of "Found by AI", the affected requests, the phases, skipped requests, and the rate without consequences.

Done when:

- [x] One browser test goes from an empty campaign to the card "Login fails", without the demo, with the other failures in its stack.
- [ ] With forty names, nothing overlaps or is cut off, and every name can be reached by keyboard.

### 8. Against the baseline

Touches `crates/service/src/analyzing.rs`, `crates/storage/src/` (`analyses.rs`, `campaigns.rs`), `web/src/ui/`, `web/src/text/en.json`, `tests/`.

- The baseline is the run of the kind "baseline" with the lowest number. Without one, nothing is compared. The page says which one was used.
- The result gets task 5's comparison and its incidents, and the notes such as "rises with users", which stand under the phases. The page lists what got better or worse, with one line each when the scripts or the load differ.
- **What starts it again:** new figures of the baseline, for all other runs. Another run as the baseline, for all runs.

Done when:

- [x] Regression gives one incident against the clean run, and none alone. Load only gives no incident either, and no note: its response times rise by 25% with each step, and a note needs 50%.
- [x] Making another run the baseline changes the comparison of every run, and new limits analyze each run once.

### 9. Moving phases

Touches `crates/storage/` (a migration), `crates/service/`, `crates/api/`, `web/src/ui/` (`PhaseEdges.tsx`, `PhasesBox.tsx`), `web/src/api/`, `web/src/text/en.json`, `web/e2e/`.

- `PUT /api/runs/{id}/phases` stores the edges a person gave and asks for the analysis again, with the rows there are. `DELETE` goes back to the guess.
- Edges move in steps of 10 s, and stay one step apart. They are saved when they are let go. The page shows them at once, and the new figures when they are there.
- They are kept with the list of files and settings they were made for. When that list changes, the guess counts again, and the page says so.

Done when:

- [x] Moving an edge, by mouse and by keyboard, changes the figures per phase, and survives a reload and new limits.
- [x] In the login cascade, the incident stays the same, and names its new phase.
- [x] The demo's tests for moving edges, by mouse and by keyboard, also run on the real page.

### 10. Time left out

Touches `crates/core/src/board/` (`rules.rs`, `entered.rs`), `crates/service/src/board.rs`, `crates/analysis/`, `web/src/ui/` (`RunChart.tsx`, `PhasesBox.tsx`), `web/src/text/en.json`, `tests/`.

- A new function on the board gives the windows of confirmed cards that aren't private, from `left_out()`. `changes_left_out` follows the same rule. When a change to the board, or an undo, makes it different for a run, the same transaction asks for that run's analysis again.
- **Figures, verdict and the shown comparison leave out** each bucket of 10 s that touches a window. Ramp-up is never left out, so a window is cut where it reaches into it.
- **Detection still sees everything,** also of the baseline. Otherwise the symptom that explains the window would vanish.
- An AI can't make a card private when that changes what counts, as `domain.md` already asks.
- The chart shades the time that was really left out, and the page says how much.

Done when:

- [x] Confirming a card with a window changes the verdict, and undoing that brings the old one back.
- [x] The incidents are the same before and after. A private card changes nothing.
- [x] A window over the ramp-up only leaves out what comes after it.

## Out of scope

| Not here | Done in |
|---|---|
| Updating the numbers of cards that are on the board, `recurs` links, cards whose incident is gone, suggestions by an algorithm | 11, with Reconcile |
| `set_sla` and other MCP tools, `query_run`, reading data for a drawing | 11 |
| Numbers in the report, limits without a cause | 12 |
| Injector logs, metrics | 14, 15 |
| The methods of JMeter and OctoPerf, and telling the editor which verdicts flip | Later, with the second method |
| A list of differences between two scripts | v1 |

## Tests

| Test | What it proves |
|---|---|
| Every scenario through upload, analysis and board, against its expected file | The whole chain gives what the command of task 5 gives |
| Clicking twice on random boards (property test) | Nothing comes twice, and nothing on the board changes |
| `scripts/replicas.mjs` with a killed worker | Jobs can run twice |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates).

## Steps

One session: 1 to 10. Two sessions: the second takes 5 while the first builds 1 to 3. Then 4 beside 6, 7 beside 8, and last 9 and 10.

## Risks and assumptions

- **The JTL is read a third time,** after reading and matching. It keeps each job simple. If the benchmark shows that people wait for it, matching can write the rows.
- **One analysis at a time** can be slow with many projects. Then the queue gets the project in its name.
- **Old workers during an update** finish matching without asking for an analysis. The hourly job finds those runs.
- **Obliterating** finds the new objects by the project's ID. The new job key, and the Parquet files in its search test, are added there by whichever of the two merges second.

### Docs to fix

| Where | Fix | PR |
|---|---|---|
| `pipeline.md` | Unconfirmed limits; what starts an analysis again; which run is the baseline; moved phases | 1, 3, 8, 9 |
| `architecture.md` | The job, its settings, and the disk it needs; moved phases ask for it | 2, 9 |
| `domain.md` | The new fields of a symptom and format 3; moved edges; private cards don't take time out | 5, 9, 10 |
| `design/HANDOFF.md` | "Put it on the board" adds new cards | 7 |
| `report.md` | Time left out: whole buckets, cut at the ramp-up | 10 |
| `decisions.md` | The choices below | 2, 6, 8, 9 |
| `frontend.md` | The comparison and the notes on the page of a run; how edges are moved there | 8, 9 |
| `tasks.md` | Status, and what task 11 takes over from here | 7 |

## Decided for Ahmed

- **"Put it on the board" adds cards directly,** without a decision for each. An algorithm may add symptoms, and one undo takes them back.
- **It never changes a card that is there.** The design leaves that to Reconcile, so until task 11 a card keeps its first numbers.
- **Figures show before limits are set.** Only the verdict and the search for incidents wait, as `pipeline.md` asks.
- **With several baselines, the one with the lowest number counts.** The documents name no rule.
- **A confirmed card that is private takes no time out.** Otherwise everyone's numbers would change, and nobody could see why.
- **Format 3 is read and written by the same release.** Nothing is released yet, so no older server can meet it.
- **Limits are copied from the newest campaign with confirmed ones.** Otherwise a copy nobody looked at would be copied again.
- **A viewer doesn't get the limits,** as with the numbers of a run.
- **A wrong YAML file** gives the line and the reason, and nothing is saved.
- **The state "refused"** of an analysis means that the run has no results that can be read.
- **The figures have p90 and p95,** for the whole run and each phase.
- **Labels that a person put on an element** count for the rows too.
- **An upload to S3 is noted before its first part,** so that the next start can end what a killed worker left.
- **The comparison waits for limits too,** because it gives incidents.
- **Better is the same rule the other way round.** `pipeline.md` only said what is worse.
- **Load only has no notes.** The point in section 8 asked for them, but each of its steps is only 25% slower, and a note needs 50%.
- **Load only is compared with two result files.** One alone has about 180 samples of each request in a step, and a comparison needs 200.
- **A finished run asks for its result every 10 seconds only when it has a comparison.** Someone else can change the baseline or the limits. The baseline itself, and a campaign without one, show such a change when someone comes back to the window.
- **A moved edge can turn an incident into a warm-up.** Slowness that breaks no limit and ends before the ramp-up does becomes the note "slow at first". The incident of the login cascade stays one, but is called a warm-up once the ramp-up lasts longer than it.
- **When two people move edges at once,** the last move counts, without a warning.
- **"Back to the guess" also forgets edges that are set aside,** so they don't come back with the old files.
- **The incidents against the baseline stand next to the others,** in `against`, not among them. When the load differs, they are only for information.
- **Moved edges stay stored when the files change,** and count again when the list is the same again. A run has one set of them, so moving an edge for the new list replaces the old set.
- **A corrected label or dependency keeps the moved edges,** unless the kinds of the phases change.
- **While files are worked on, no edge can be moved.** The page gets `phases_changed`, as for an older guess.
- **Detection goes by the moved phases.** Throughput is only looked at on a level, so that sign can come or go with an edge.

## Evidence

1. Limits of a campaign.
   - The limits of the last campaign: `a_new_campaign_starts_with_the_limits_of_the_last_one` in `tests/slas.rs`, and "limits come from a file, and count for the next campaign after one click" in `web/e2e/limits.spec.mjs`.
   - The YAML file: `a_yaml_file_is_read_and_not_saved` in `tests/slas.rs`, `a_wrong_value_comes_with_its_line` in `crates/analysis/tests/slas.rs`, and the same browser test.
   - Who can change them: `an_editor_changes_limits_and_a_viewer_does_not` in `tests/slas.rs`, and `closed_routes_show_nothing_of_another_workspace` in `tests/routes.rs`.

**Section 2, the analysis job.**

| Done when | Tests |
|---|---|
| Every scenario, and a JTL alone | `every_scenario_gives_its_phases_and_figures`, `results_alone_are_grouped_by_label` in `tests/analyses.rs` |
| Two files at once, a script that fails, one that is left out | `files_that_finish_together_give_one_result`, `a_script_that_cannot_be_used_leaves_the_labels` in `tests/analyses.rs` |
| A worker killed in the middle, stopped, or too late | `scripts/replicas.mjs`, and `a_second_start_leaves_one_set_of_rows` and `a_stop_or_another_file_during_an_analysis_leaves_nothing` in `tests/analyses.rs` |
| A new file while ten analyses wait | `a_new_file_is_read_while_ten_analyses_wait` in `tests/analyses.rs` |
| The time from the last file read to the result | `scripts/benchmark.mjs` with `crates/analysis/examples/analyze.rs` (3.0 s for a JTL of 200 MB), and `scripts/replicas.mjs` with Postgres and S3 |

Two boxes stay open until the heavy set runs at the end: the killed worker, which `scripts/replicas.mjs` shows, and the time that the benchmark prints.

**Section 3, verdict and incidents.** The tests are in `tests/analyses.rs`.

| Done when | Tests |
|---|---|
| Broken limits and incidents of the expected files | `every_scenario_gives_its_broken_limits_and_incidents` |
| Files, settings, main script, label, dependency | `a_change_of_one_run_reads_its_results_again` |
| The limits | `new_limits_analyze_the_campaign_from_the_stored_rows` |
| Our calculation, and runs that were never analyzed | `the_hourly_job_finds_old_and_missing_analyses` |
| Limits changed twice quickly | `limits_changed_twice_give_one_result_with_the_second` |
| The hourly job leaves alone a run without a JTL and one that failed | `the_hourly_job_finds_old_and_missing_analyses` |
| The main action (section 2) | `the_main_action_breaks_its_limit_most` |

**Section 4, the run page.** The browser tests are in `web/e2e/run-results.spec.mjs`.

| Done when | Tests |
|---|---|
| Login cascade and a test with three steps, against their expected files | "a login cascade shows the numbers of its expected file", "a test with three steps shows each of them" |
| Analyzing, limits missing, failed, and the rest without a reload | "the page says that a run is analyzed and that limits are missing, and shows the rest without a reload", "an analysis that failed keeps the numbers from before", "results that can't be read give no numbers, and the page says so", and `web/src/ui/readResult.test.tsx` |
| No script, so no limit is checked | "without a script the page says that no limit was checked, until there is one" |
| A choice between two scripts, and results that are left out | "the numbers come after the choice of a script", "leaving out the only results says so" |
| Rounding, limits that only a phase breaks, too few samples | `web/src/ui/against.test.ts` and `web/src/ui/readResult.test.tsx` |
| Accessibility, and the demo | `expectAccessible` in each of these, "every state of RunResults is accessible" in `web/e2e/components.spec.mjs`, and `web/e2e/ready-run.spec.mjs` |
| Names, and failures that go back to another element, in the result | `every_scenario_gives_its_broken_limits_and_incidents` in `tests/analyses.rs` |

**Section 8, against the baseline.** Without another file, they are in `tests/analyses.rs`.

| Done when | Tests |
|---|---|
| Regression against the clean run, and alone. Load only from two injectors, so that its first step is really compared. | `a_regression_only_shows_against_the_baseline` |
| Another run as the baseline, and a result that comes too late | `another_baseline_compares_every_run_again` |
| New limits analyze each run once | `new_limits_analyze_the_baseline_and_the_others_once` |
| New figures of the baseline, the same ones again, and none | `new_figures_of_the_baseline_compare_the_others_again` |
| What is better is listed, and is no incident | `the_baseline_is_only_beaten_by_a_clear_difference` in `crates/analysis/tests/incidents.rs` |
| The page: what got worse, other scripts and another load | "a run says what got worse since the baseline, and what makes the comparison weaker" in `web/e2e/run-results.spec.mjs`, and `web/src/ui/readResult.test.tsx` |
| The page: another baseline, without a reload | "another baseline changes the comparison without a reload" in `web/e2e/run-results.spec.mjs` |
| The page: the reason when nothing could be compared, the phases that were left out, and when it asks again | `web/src/ui/readResult.test.tsx` |
| The notes under the phases | "notes stand under the phases" in `web/src/ui/readResult.test.tsx`. Load only has none: its response times rise too little, as `more_load_alone_is_none` in `crates/analysis/tests/incidents.rs` says. |

**Section 9, moving phases.** Without another file, they are in `tests/analyses.rs`.

| Done when | Tests |
|---|---|
| The figures per phase, a reload, new limits, and the way back | `a_moved_edge_changes_the_figures_per_phase`, and `moved_edges_keep_the_kinds_and_count_the_users_again` in `crates/analysis/tests/phases.rs` |
| The incident of the login cascade | `the_login_incident_names_its_new_phase` |
| Other files or settings, and the same ones again | `moved_edges_only_count_for_their_files` |
| Edges that don't fit, an older guess, and who may move them | `edges_that_do_not_fit_are_refused`, `edges_only_go_where_every_phase_keeps_10_s` in `crates/core/src/analysis.rs`, and `closed_routes_show_nothing_of_another_workspace` in `tests/routes.rs` |
| A late result, the edges of the baseline, and those of the run that is compared | `moved_edges_of_the_baseline_compare_the_others_again` |
| The page by keyboard, with the figures from before, a reload, new limits and the way back | "an edge moved by keyboard changes the figures per phase, and stays after a reload and new limits" in `web/e2e/run-results.spec.mjs` |
| The page by mouse, and other files | "an edge of a real run is dragged with the mouse, and only counts for its files" in `web/e2e/run-results.spec.mjs` |
| Several edges close together, by keyboard and by mouse, and the time each says | "edges close together don't cross, and each says its time" in `web/e2e/run-results.spec.mjs` |
| The page after a refusal | "an edge that is refused goes back, and the page says why" in `web/e2e/run-results.spec.mjs` |
| Where the page puts the edges | `web/src/ui/movedEdges.test.ts` |
| The demo | `web/e2e/ready-run.spec.mjs`, as before |

**Section 10, time left out.**

| Done when | Tests |
|---|---|
| A confirmed card changes the verdict, and undoing brings the old one back. The incidents stay, and a result with the other time comes too late. | `a_confirmed_card_leaves_time_out_until_it_is_undone` in `tests/analyses.rs` |
| A private card changes nothing. Time left out of the baseline compares the others again, with the same incidents. | `time_left_out_of_the_baseline_changes_no_incident` in `tests/analyses.rs` |
| A window over the ramp-up | The same test, and `whole_buckets_after_the_ramp_up_are_left_out` in `crates/analysis/src/left_out.rs` |
| An AI can't make such a card private | `ai_never_makes_time_left_out_private` in `crates/core/tests/board/entered.rs` |
| The shading and the sentence | "time that is left out is shaded, and the page says how much" in `web/src/ui/readResult.test.tsx` |

**Sections 5 to 7, from incidents to cards.** Checked on 2026-12-28. The tests are in `crates/core/tests/board/`, `tests/incidents.rs` and `web/e2e/first-card.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| Older format files | `format.rs`, and `cases.test.ts` in the browser |
| The new fields of hidden cards | `visible.rs`, with a marker in each of them |
| The demo | Its browser tests, and `a card without any of it looks as before` |
| The login cascade | `the_login_cascade_is_one_card_with_what_it_explains` |
| Forty slow requests | `forty_slow_requests_are_one_card_with_forty_names` |
| A second click | `a_second_click_only_adds_what_is_new` |
| Removed, or undone | `a_card_that_a_person_removed_stays_away` and `one_undo_takes_everything_back_and_the_next_click_brings_it_again`, on the server also `one_undo_takes_the_cards_back_and_a_click_brings_them_again` |
| Two people at once | `clicks_at_once_on_two_servers_give_each_incident_once` |
| From an empty campaign to "Login fails" | `a failed login becomes one card, with the other failures in its stack` |
| Forty names on the screen | `a card about forty requests names one and counts the others, and opened it names all`. No browser test measures the overlap, so the box stays open. |

## Noticed, not done

- **A killed worker leaves its folder** `redthread-analysis-…` in `TEMP_FOLDER`. In a container it goes away with the container.
- **What a given-up analysis wrote to S3** stays until something changes in its run.
- **A YAML file with a limit of 0 ms** fills the form, which then asks for a number above 0.
- **Rows that don't say whether they are a request or a user action** count as requests on the run page. When they are user actions, their requests count twice.
