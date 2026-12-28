# 5. Reality check

Status: approved

## Goal

`redthread analyze <folder>` reads the files of a campaign and prints which limits are broken, what went wrong and when. Then it proves itself on three real tests, against the report already written for them.

## Overview

| # | Pull request | Waits for | Same time as |
|---|---|---|---|
| 1 | [Rows](#1-rows) | - | 2 |
| 2 | [Scenarios with failures](#2-scenarios-with-failures) | - | 1 |
| 3 | [Figures](#3-figures) | 1 | 4 |
| 4 | [Scenarios with load](#4-scenarios-with-load) | 2 | 3 |
| 5 | [Phases](#5-phases) | 3, 4 | 6 |
| 6 | [Cascades and outages](#6-cascades-and-outages) | 1, 2 | 3, 4, 5 |
| 7 | [The command and SLAs](#7-the-command-and-slas) | 5, and `script-page` of task 6 | 6 |
| 8 | [Incidents](#8-incidents) | 6, 7 | - |
| 9 | [Load, baseline and ramp-up](#9-load-baseline-and-ramp-up) | 8 | - |
| 10 | [The check on real tests](#10-the-check-on-real-tests) | 9 | - |

"After 6" and task 9 can be built beside any of these. They share only `Cargo.toml`, `Cargo.lock` and the list of modules in `core`.

## In scope

Everything is in `crates/analysis` (empty today) and `crates/testgen`, except what a pull request names. Types that tasks 10 to 12 store or show go into `crates/core/src/analysis.rs`, each with the pull request that first fills it: phase, figures, SLA rules, verdict, incident.

New dependencies: `datafusion` 56.1.0 (Apache-2.0, fits our `object_store` and Rust versions; only `sql`, `parquet` and `datetime_expressions` switched on), and `serde-saphyr` 3.2.0 (MIT or Apache-2.0) for the YAML of the SLAs. Parquet is used through DataFusion, so there is one version of it.

### 1. Rows

Reading follows `crates/script/examples/check.rs`: `jmx::read`, `Script::new`, then per JTL a `Matcher` and a `Checker`, fed by `jtl::read`. Two Parquet files come out:

- **`rows`:** file, line, `RowKind`, start, elapsed, pauses, element, matched, guessed or unmatched, label, code, success, thread, injector, active threads of the test and of the group, bytes, latency, connect. Labels go through `jmx::clean_label`. A row is written when its `Match` arrives. The matcher holds at most a million rows, so memory stays bounded.
- **`needs`:** every `Placed` that failed, or that needed a value from a failed one: file, row, start, success, thread, iteration, element, and those failed ones.

Done when:

- [x] For the two existing scenarios, `rows` holds every row of the JTL once, with the element that `testgen` says.
- [x] A planted token in a label is in no Parquet file.
- [x] `cargo deny` passes without a new exception.

### 2. Scenarios with failures

`simulate.rs` knows one fault today, a failing login. It becomes a list of faults that name a request, a time and what happens. `Expected` gets optional fields: the kind of symptom, several affected elements, phases, broken limits, the baseline. Every scenario, old and new, gets an SLA file next to its expected file. All are written by hand, before any detection exists.

| Scenario | How | Expected |
|---|---|---|
| Error burst | Half of `Get product ${productId}` fails with 5xx for 3 minutes | One incident |
| General outage | Every request of both thread groups fails for 2 minutes | One incident, no cascade |
| Regression | The clean run with one user action 1.6 times slower, and another seed | None alone. One incident against the clean run. |

Done when:

- [x] Script, results and metrics of the clean run and the login cascade are byte for byte as on `main`, for seeds 1, 7 and 4242.
- [x] A test compares the rows of each new scenario with its expected file, as `tests/scenarios.rs` does for the login cascade.

### 3. Figures

- **`counts`**, a third Parquet file: per element and 10 s, the samples and failures for each millisecond. **`threads`**, a fourth: per file, injector, thread group and 10 s, the active threads. Everything after this reads these two, except cascades.
- **Two kinds of rows never add up:** user actions and requests are kept apart by the kind of their element, and by `RowKind` when a row is unmatched.
- **Methods:** a trait `Method` gives the figures of a part of a run: count, errors, throughput, average, percentiles. Only `Default` exists: exact, nearest rank. Detection always takes `Default`.
- **DataFusion's memory** is limited to 512 MB and 4 partitions, and spills to the temporary folder. Both are settings, which task 10 fills from the server's config.

Done when:

- [x] Count, errors, average, p90 and p95 per element equal those from plain sorting of the rows, for the run and for any span of whole buckets (property test).
- [x] Two JTLs of one run give the same figures as one JTL with all their rows.
- [x] With the limit set to 64 MB, a 2 GB JTL takes at most 20% more memory at its peak than one of 200 MB.

### 4. Scenarios with load

| Scenario | How | Expected |
|---|---|---|
| Load only | Three thread groups of the same size, starting at 0, 400 and 800 s and all ending at 1,200 s. Latency rises with the planned number of users. | Three steps, no incident |
| Pool saturation | Latency climbs to six times normal in 5 minutes. `db_pool_active` is full 20 s before. | One incident. Task 15 reads the metric. |

Thread groups get a start delay, in the simulator, the JMX and the metrics.

Done when:

- [x] Both points of pull request 2 hold for these too.
- [x] The JMX, the JTL and the metrics of load only have the same number of users over time.

### 5. Phases

They come from the `LoadShape` of the main thread groups added up, and are then checked against the active threads. If those reach a level more than 30 s off plan, they win and the output says so. Without a usable shape they decide alone.

- **A level** is 60 s or more in which the users change by at most 1% of the peak. It goes on while no more than 5% of its users are lost. A slow climb is no staircase: when three or more in a row each rise by less than 5% of the peak, only the last counts.
- **Phases:** the ramp-up before the first level, each level, each climb between two, and the ramp-down after the last. One level is called steady load, several are steps. Without a level, ramp-up ends at 95% of the peak.
- **A step**, below, is a level with the climb or ramp-up before it. A climb after the last level belongs to the last step. A run without a level is one step.
- They start and end on whole buckets, and are an input of all that follows, because task 10 lets people move them.

Done when:

- [x] For every scenario, the phases match the expected file to one bucket, also with the shape taken out of the JMX.

### 6. Cascades and outages

By the rules of [script-model.md](../script-model.md#cascade-failures). One pass over `needs` gives each failed row the first failure it goes back to, or none. It returns the attributed failures per element and bucket, for the rates without consequences.

- **A dependency counts** when its `JtlCheck` is consistent, or when there were too few cases to tell, then marked as guessed. Contradicted ones don't count, nor those where the request fails anyway.
- **Per row, not per request:** a 401 in a thread whose login worked is a failure of its own.
- **Outage:** in 30 s, at least 3 requests, and half of all with 3 or more samples, fail at 20% or more. The totals come from `counts`. Samples that needed a failed one count neither as failed nor as run. No request is attributed inside an outage, and what fails later for a value lost in it goes under it.
- **A failed user action** goes under the first failed request inside it, and whatever that one goes back to.
- **Skipped** requests come from `Checked.skipped` and are listed with their cause.

Done when:

- [x] Login cascade: every failed row of the elements in `consequences` and `failed_containers` of the expected file is under the login, and no row of those in `must_stay_healthy` is.
- [x] General outage: no failed request of the window is attributed to another one.
- [x] A request that fails in the same minutes, in threads whose login worked, is not under the login.
- [x] With `Twist::next_loop`, exactly the five requests that need the token and their two user actions are listed as skipped, each with its count from `Truth::skipped`.

### 7. The command and SLAs

`redthread analyze <folder> --slas <file>` in `bins/redthread`, without server, database or network.

- **Runs:** each folder directly inside that holds a JTL, and the folder itself if it does. `--run <name>=<file>,<file>` names the files instead. `--baseline <name>` picks the baseline; without it nothing is compared.
- **The main script and its included files** are found as in `main_script` of `crates/service/src/matching.rs`. That logic moves to `crates/script`, takes names and `Jmx`, and returns positions. `service` maps them to its IDs.
- **Import settings** (timezone, day order, start or end, broken lines) are flags that apply to every JTL. An error names the flag that solves it.
- **It never writes into the folder.** Its Parquet files are temporary.
- **SLA file:** the YAML in [pipeline.md](../pipeline.md). A metric that isn't in it isn't checked. Without a file, the command says that limits are required and stops.
- **An SLA covers** the outermost user actions, and requests outside any. An override may name any user action or request. Under 20 samples it says "too few to say".
- **Verdict:** per transaction and limit, for the whole run, with each phase next to it.
- **Output**, plain text: runs and what was read, phases, broken limits, then what couldn't be tested and why. Guesses are marked. Thread groups without a shape are named.

Done when:

- [x] For every scenario, the broken limits match the expected file. The printed text is kept as a snapshot.
- [x] A user action that passes in steady load and fails in ramp-up is printed exactly like that.
- [x] No SLA file, a folder without a JTL, and an unclear date order each stop with a sentence that says what to do.
- [x] The folder has the same files with the same content afterwards.
- [x] The tests of `crates/service` pass unchanged.

### 8. Incidents

**One detector for spikes, bursts and change points**, on fixed 30 s windows. Every number sits in `crates/analysis/src/limits.rs`.

- **Normal** is the rolling median at its best 5 minutes of the step, or half of the step if that is shorter, with the scaled MAD of its windows. For errors, it is that of the best step.
- **Out of line:** two windows in a row beyond the limit. Two normal ones end it. The start goes back to the first window that is 3 MAD and 20% off normal.
- **Its name:** up to 2 minutes is a spike, longer is a burst, until the end of the phase is a shift.

| Series | Beyond the limit |
|---|---|
| Median of successful samples, per request | 1.5 times normal, 5 MAD and 50 ms above it. Windows widen to 60 and 120 s until they hold 10 samples. |
| p90, the same | Twice normal, 5 MAD and 50 ms. At least 20 samples. |
| Error rate, per request, without attributed failures | 3 failures, 1%, and 3 times normal or 20 points above it, whichever is lower |
| Requests per active thread, per thread group | 30% below normal. Levels only. |
| SLA | One window of 60 s over the limit, with 30 samples. Start and end are those of the window. |

In ramp-down only errors and SLAs count.

- **Incident:** stretches that share at least half of the shorter one become one. One that covers a whole phase only joins others that cover it too. The worst signal names the incident: errors, then SLA, latency, throughput. It lists the affected requests and user actions, its phases and its consequences. Error rates now also show without consequences, next to the full rate.
- **Order:** behind a broken limit of the run first, then a broken limit in a window, then the rest, each by affected samples.

Done when:

- [x] Login cascade, error burst, outage and pool saturation give exactly the incident of their expected file, with start and end within 60 s. The clean run gives none, with 20 more seeds too.
- [x] Forty requests that turn slow at once give one incident with forty names.
- [x] Each number in `limits.rs` has a hand-made case on both sides of it, except two under "Noticed".
- [x] Any rows give a result, never a crash (property test).

### 9. Load, baseline and ramp-up

- **More users or a real problem:** a slow stretch with over 10% more users than normal is a note, "rises with users". It is an incident when a limit breaks, errors rise, or it is 1.5 times slower than at the same number of users elsewhere in the run.
- **Between steps:** when a step's normal is 1.5 times and 50 ms above that of the one before, that is the same kind of note, "slower from N users".
- **Against the baseline:** the same phase, matched by the path of names, because an `ElementId` changes with every edit of the script. Slower by 20% and 20 ms, or one point more errors, with 200 samples on both sides. If the peak users differ by over 10%, it is only information. The output says when the scripts differ.
- **Ramp-up:** a stretch that ends within the climb is a warm-up. One that is still open at the end of the climb is the first break, given with the users at its start. It has recovered if it ends before the step does.

Done when:

- [x] Load only and regression give exactly what their expected files say, load only with 20 more seeds too.
- [x] A hand-written warm-up, a break at a known number of users, and a recovery are each reported, with the users right to one bucket.
- [ ] `just merge-check` shows the time of `analyze` on the 200 MB JTL (`crates/analysis/examples/analyze.rs`, `scripts/benchmark.mjs`).

### 10. The check on real tests

Nothing from it goes into the repo: no name, no number, no folder. Output and lists stay in the notes folder of the sessions.

1. A helper takes the agreed limits, and only those, from the report into an SLA file. If the report has none, the file holds limits that can't break, and the list says "SLA not tested".
2. Run `analyze` on the baseline, average and peak test, and save the output.
3. Only then open the report. List the problems in its summary, then what was found, missed and extra. Ahmed judges the extra ones.
4. **It passes** when every problem in the report's summary is found, each run has at most 5 false incidents, and the baseline at most 2.
5. If it fails, fix the rule, show it on a synthetic scenario first, and run again. After two rounds stop and report, or the rules end up fitted to these three tests.

Also here:

- **Plugin thread groups:** if the output names some, read the shape of those kinds into `LoadShape`.
- **Cookie logins and properties** ([noticed in task 4](04-script-model.md#noticed-not-done)): note whether they hide a real cascade. Building it is another task.
- **Heimr** (AGPL, so only run, never copied): `heimr analyze --no-llm` in a throwaway environment, on the synthetic login cascade and pool saturation. What it finds and Redthread doesn't goes under Evidence.

Done when:

- [x] Either the check passed, or two rounds were run and `tasks.md` still says "in progress" for task 5, until Ahmed decides.
- [ ] The list was made after the output was saved, and Ahmed has it, with the expected files of the five new scenarios. No merge waits for his review.
- [ ] No commit holds a label, thread group, host, address, company name or measured value from the real files or the report.
- [x] The Heimr list is in this plan.

## Out of scope

`redthread anonymize`, which was dropped. Rows in S3, SLA and method settings in the app, incidents on the board and moving phases (10). Time left out of the numbers (10, 12). Injector logs with their scenario, and metrics (14, 15).

## Tests

| Test | What it proves |
|---|---|
| Each scenario through the whole chain, against its expected file | Phases, broken limits, incidents and cascades are what a person expects |
| Figures against plain sorting (property test) | No averaged percentiles, no mixed units, nothing counted twice |
| Both sides of each number in `limits.rs` | Each rule does what its line says |
| Bytes of the two old scenarios | The generator still gives what tasks 3 and 4 were tested with |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates).

## Risks and assumptions

- **The numbers in `limits.rs` were tried on simulated data only.** Real tests are wider.
- **A request that is bad from start to end** looks normal to the detector. Only an SLA or the baseline finds it.
- **An outage of a script where nearly everything needs the login** still looks like a cascade.
- **Scripts that run inside JMeter** count as requests that stay healthy. When they are more than half of all, an outage isn't found.
- **Several JTLs of a run:** their active threads are added up, and the output says so. Those of several injectors in one JTL too, by the name that JMeter puts before each thread. When the name of the thread group begins with a variable, the two can't be told apart, so such a file shows the threads of the largest injector.

### Docs to fix

| Where | Fix | PR |
|---|---|---|
| `tasks.md`, `crates/ingest/CLAUDE.md` | `anonymize` goes. Claude may read the real files, never change them. The agreed limits may come from the report. The managing session changes `CLAUDE.md` and `quality.md` itself. | 1 |
| `domain.md` | Where the new types are. The script types are no sketch any more. | 3 |
| `pipeline.md` | What a phase, a transaction, normal and an incident are. Ramp-down is checked for errors and SLAs only, throughput on levels only. The method interface exists, its setting comes in 10. | 5, 7, 8, 9 |
| `script-model.md` | Which dependencies count, and the outage rule | 6 |
| `decisions.md` | The choices below | 8 |

`.claude/settings.json` still refuses to open the real files. Only Ahmed changes that, and nothing here waits for it.

## Decided for Ahmed

- **One detector instead of three.** Spikes, bursts and change points differ only in how long they last.
- **An SLA covers user actions, not every request.** That is what a client agrees on.
- **Overlapping means sharing half of the shorter one.** Otherwise a chain of short overlaps turns a whole run into one incident.
- **The limits for the real tests come from the report,** and nothing else does. They were agreed, not found.
- **Failure messages aren't stored.** They can hold anything, and the line number finds them in the original.
- **One file of limits for all scenarios,** written next to each run. A healthy checkout takes half of what its limit allows.
- **The burst** is from 09:08 to 09:11 with code 500, **the outage** from 09:12 to 09:14 with code 503. The script that runs inside JMeter goes on during the outage.
- **After the outage,** shoppers whose login failed in it get 401 until their iteration ends, at most a minute later. This belongs to the outage.
- **The regression is the checkout,** with its three requests. It takes other random numbers than the clean run of the same seed by itself. Its incident starts with the steady load, because the ramp-up has fewer than the 200 samples a comparison needs.
- **`rows` also holds the number of each row,** because `needs` names failed rows by file and row.
- **A row without an element or a thread is in `rows` only,** also when it failed. Nobody can say what it needed.
- **The active threads have a file of their own,** `threads`, per thread group and for the whole test. JMeter counts them when a sample ends, while samples belong to where they start. Until the next sample of an injector ends, its last number holds.
- **Throughput is per second in which the test ran.** A part that reaches past the first start or the last end counts only up to there.
- **A row that doesn't say its kind** and has no element is listed on its own, and never added to requests or user actions.
- **Load only** is three groups of 20 shoppers, each there within 2 minutes. Response times are 1, 1.25 and 1.5 times the usual ones. That breaks no limit, and stays clear of the 1.5 times between two steps that would be a note.
- **The full pool** breaks SLAs, so its incident is an SLA incident. It slows down from 09:07 until the end, because it doesn't empty under the same load. Everything that needs the database gets slower. The login page and the stock feed don't need it.
- **A ramp-up or ramp-down of a single 10 s** joins the level next to it. It is the first requests of the test or the last ones on their way.
- **A test stopped by hand** is on plan until then.
- **Threads that die don't make a step,** up to 5% of a level. Otherwise a single one of 50 would, and the steady load would have nothing to be compared with in the baseline.
- **A slow ramp-up is one ramp-up.** By the 1% alone, 200 users in 80 minutes would be 67 phases.
- **The script can't plan** a load that is the default of a property, a test that loops end, or groups that run one after the other. The active threads decide there, and the output doesn't call it off plan.
- **The users are those of the whole test,** between the first start and the last end of the main groups. Added up per group, one that waits would be missing.
- **Without a plan and without active threads,** the whole run is one steady phase, and the output says so.
- **Two passes over `needs`,** because the outages have to be known before anything is attributed. Memory holds the last failure of each request per thread, and one number per cause, element and pair of 10 s, not every row.
- **The 30 s of an outage** can begin in any 10 s, and the 10 s at both ends in which all is well are cut off. By whole half minutes, the edges of an outage looked like a cascade, and a short one was missed.
- **An outage goes on** when errors start the next loop, so that only the first requests run, and while everyone waits for a server that hangs. Otherwise one outage would be several.
- **`--baseline` comes with pull request 9,** which is the first to compare anything.
- **The folder itself is a run too** when it holds a JTL, next to the folders in it. With one or the other, its results were left out without a word.
- **A script next to the folders of the runs** counts for each run that has none of its own.
- **The same results twice in one run** stop the command, also when one of them is packed. Every request would count twice.
- **Files of one run that don't overlap in time** get a line that points to `--run`.
- **A number that looks like its limit** but is over it is printed as "just over 1 s".
- **Limits that hold** are one line per transaction. Broken ones get a line for each phase.
- **At most 10 labels** that fit nothing are listed by name, the most frequent first. The rest is one number.
- **"A whole phase"** in the rule for incidents means a whole level. A climb between two steps can last only a minute, so a short burst that covers it would be kept apart from others at the same time.
- **The time of an incident** comes from its other signs when it has any, because the windows of the limits are longer. A limit that is broken for much longer than something else is an incident of its own.
- **How much a number moves** is also measured from one window to the next, over the whole step. The best part also has at least 5 windows. By the MAD of the best 5 minutes alone, requests with few samples would look slower in most runs without any problem.
- **An error limit in a window** needs 3 failures too. Otherwise a single one in a quiet minute is an incident. A failure in a user action counts against its limit, although it goes back to a request.
- **Two minutes within a limit** end an incident of that limit, as two normal windows do for the others.
- **An outage in which no request alone has 3 failures** in a window is still an incident.
- **Throughput leaves out windows in which most requests fail.** A server that refuses at once gets many more of them.
- **A user action that the end of the test cuts off** is left out of the detector, for all measures. The verdict of the whole run still counts it, as JMeter does.
- **The affected samples** are those of requests. User actions hold the same time again, so they count only when no request is affected.
- **"At the same number of users"** means windows with 10% more or fewer. If at least half of a slow stretch is also slow for so many users, all of it is the incident. Otherwise only that part is, and the rest is a note.
- **A step slower than the one before without more users** is an incident, not a note.
- **A warm-up of response times alone is a note.** With errors or a broken limit it is an incident that says it is a warm-up.
- **A long stretch that rises with users** only joins others that share half of the longer one. By half of the shorter one, it would take in every spike.
- **Phases of the baseline are matched by kind and order,** and each worse phase is one incident.
- **The scripts are compared by the content of their files.**
- **A request that fails at least half the time even at its best** never worked, so all of it is one incident. Compared with its own best, it came and went.
- **The error limit of a user action** belongs to the failing request in it. On its own it reached much further, and joined problems that have nothing to do with each other.
- **When only the user action breaks its limit,** the requests behind it are named with it.
- **A shift** doesn't end with a ramp-up or climb, because more users follow.
- **A slower step that is over later,** with at least as many users, is an incident and no note.

## Evidence

**Pull request 1**

| Point | Shown by |
|---|---|
| Every row once, with its element | `every_row_of_the_clean_run_is_written_once`, `every_row_of_the_login_cascade_is_written_once` |
| Failed rows and those that needed one | `needs_hold_the_failed_rows_and_those_that_needed_one`, against the rows and the iterations `testgen` knows |
| No token from a label | `a_token_in_a_label_is_in_no_file` |
| Licences | `cargo deny check`, with `deny.toml` unchanged |
| Memory stays bounded | QA: 58 MB for a JTL of 50 MB, 92 MB for 250 MB, 101 MB for 500 MB |

The review found that after a failed write, the rest of the rows piled up in memory. It also showed three faults that no test caught. All are fixed. QA read the files back with SQL, for all five scenarios as CSV and XML, with missing columns and with three files in one run. Every row and every need was right. An empty response code was stored as a text, and is now left out like an empty thread. The tests caught all faults planted by hand, except those that change nothing in the files.

**Pull request 2**

| Point | Shown by |
|---|---|
| Both older scenarios are unchanged | `older_scenarios_stay_byte_for_byte`, with hashes of the files `main` wrote |
| Every row fits the expected file | `error_burst_and_outage_match_the_expected_results`, `regression_is_slower_only_where_expected` |
| Phases and broken limits, of all five scenarios | `phases_follow_the_threads`, `broken_limits_are_the_expected_ones` |

The expected files were written before the generator could make the new scenarios. The tests found one mistake in them: after the outage, a 404 for an order lost in it. It can't happen, because the outage lasts four times as long as the way from login to order, so the login is always lost too.

The review found that the incident of the regression began in the ramp-up, against the 200 samples above, and that no test showed the burst hitting all shoppers. Both are fixed. QA checked ten seeds of each scenario with scripts of its own and found no mistake in the scenarios or in the limits. The tests caught all fifteen faults planted by hand.

**Pull request 3**

| Point | Shown by |
|---|---|
| Figures equal plain sorting | `figures_equal_plain_sorting`: 48 random runs, whole and in parts, with a user action and a request of the same name |
| Two JTLs give what one gives | The same test |
| Memory | Limit of 64 MB: 214 MB at the peak for a JTL of 200 MB, 239 MB for one of 2 GB, which is 12% more |
| Active threads | `threads_are_those_of_the_results_and_add_up_over_files`, `a_quiet_file_still_counts` |

The review found that the figures of a whole run lost the samples before its first full 10 s. The review and QA both found that a file without a sample in 10 s was missing from the active threads. Both are fixed. QA worked out 120 variants of 15 runs on its own, with 13 parts of each run, and all figures were equal. The tests caught all faults planted by hand.

**Pull request 4**

| Point | Shown by |
|---|---|
| Every row fits the expected file | `response_times_of_load_only_rise_with_each_step`, `pool_saturation_slows_down_what_is_expected`, `broken_limits_are_the_expected_ones` |
| Script, results and metrics have the same users | `script_results_and_metrics_have_the_same_users`, for all seven scenarios |

The review and QA found that the metrics of load only showed a full pool too, and that its response times sat on the limit between two steps. It has fewer users now and rises less. The incident of the full pool was called latency, although it breaks SLAs. JMeter 5.6.3 starts and stops the groups at the same times. The tests caught all faults planted by hand.

**Pull request 5**

| Point | Shown by |
|---|---|
| Phases match every expected file, with and without the shape | `phases_are_those_of_the_expected_files`, for all seven scenarios |
| 30 s off plan, 60 s, 1%, 95% | `threads_win_when_they_are_more_than_30_s_off_plan`, `a_level_is_60_s_within_1_percent_of_the_peak` |
| Threads that die, slow ramp-ups, late answers, short spikes | `threads_that_die_do_not_end_a_level`, `a_slow_climb_is_no_staircase`, `an_answer_that_comes_late_is_on_plan`, `a_spike_of_a_minute_is_on_plan` |
| A JTL without active threads | `the_script_alone_gives_the_phases` |
| Several injectors in one JTL | `one_file_of_two_injectors_gives_the_threads_of_two_files` |

The review and QA found that ordinary tests came out as off plan or as many steps: a dead thread, a group with rare requests, a late last answer, a spike of a minute, loops, a ramp-up of an hour. All are fixed and tested.

**Pull request 6**

| Point | Shown by |
|---|---|
| Everything that needs the login is under it, and nothing else | `every_failure_of_the_cascade_is_under_the_login` |
| Nothing is attributed to a request in an outage | `nothing_in_an_outage_goes_back_to_a_request` |
| A failure of its own in the same seconds | `a_failure_of_its_own_stays_one` |
| Skipped requests | `what_never_ran_is_listed_with_its_cause`, with two JTLs |
| The limits of an outage | `an_outage_is_three_requests_and_half_of_all_at_20_percent`, `two_requests_are_no_outage` |
| Any start and end, a server that hangs, errors that start the next loop | `an_outage_begins_and_ends_in_any_10_seconds`, `an_outage_goes_on_when_errors_start_the_next_loop` |
| One login per thread, two files, user actions in user actions | `a_login_at_the_start_counts_for_the_whole_thread`, `threads_of_two_files_are_not_the_same`, `every_user_action_around_a_failure_goes_under_its_cause` |

The review and QA each compared it with a program of their own: 60 scenario runs, 24 simulated runs and 250 random ones gave the same causes. They found the outages that were cut in pieces or missed at the edges.

**Pull request 7**

| Point | Shown by |
|---|---|
| Broken limits match every expected file, for the run and each phase | `broken_limits_are_those_of_the_expected_files` |
| The printed text of every scenario, and the folder stays as it is | `the_scenarios_print_what_they_show` |
| Fails in the ramp-up only | `a_limit_that_only_the_ramp_up_breaks_is_printed_like_that` |
| What stops it says what to do | `what_stops_it_says_what_to_do`, `a_file_that_makes_no_sense_says_why` |
| Runs from folders and by name | `each_folder_is_a_run_and_named_files_are_one` |

**Pull request 8**

| Point | Shown by |
|---|---|
| The incidents of the expected files, within 60 s, with their affected requests and consequences | `each_scenario_has_the_incidents_of_its_expected_file`, with 3 seeds each |
| None in the clean run | `a_clean_run_has_none`, with 24 seeds |
| Forty slow requests are one incident | `forty_slow_requests_are_one_incident` |
| Both sides of the numbers for each measure in `limits.rs` | The other tests in `crates/analysis/tests/incidents.rs` |
| Any rows give an answer | `any_rows_give_an_answer` |
| Ordinary noise, with few samples too | `ordinary_noise_is_none_however_rare_a_request_is`, `what_gets_slow_and_rare_is_still_found` |
| Single failures, and failures in a user action | `single_failures_are_neither_an_incident_nor_its_start`, `a_user_action_breaks_its_limit_by_what_fails_in_it` |
| Outages, long broken limits, a server that refuses at once | `an_outage_is_an_incident_even_with_few_requests`, `a_limit_that_is_broken_much_longer_is_an_incident_of_its_own`, `a_server_that_refuses_at_once_does_not_set_the_usual_throughput` |

**Pull request 9**

| Point | Shown by |
|---|---|
| Load only has no incident and no note | `more_load_alone_is_none`, with 24 seeds |
| The regression shows only against the baseline, and a clean run doesn't | `a_regression_only_shows_against_the_baseline` |
| Warm-up, break and recovery, with the users | `a_warm_up_ends_while_users_are_added`, `what_breaks_in_the_ramp_up_says_with_how_many_users` |
| Rises with users, and a real problem next to it | `a_spike_shows_although_more_users_are_slower` |
| Slower steps, both sides of the numbers | `a_slower_step_is_a_note_only_with_more_users` |
| The numbers of the comparison, both sides | `the_baseline_is_only_beaten_by_a_clear_difference` |
| What is printed | `a_run_is_compared_with_the_baseline` |
| A request that never works is one incident | `what_fails_all_the_time_is_one_incident` |
| A user action and what failed in it | `a_user_action_is_no_incident_beside_what_failed_in_it` |
| Notes don't repeat an incident | `what_an_incident_says_is_no_note` |

QA tried made-up runs of its own. It found one problem that was listed as several, the same thing as a note and an incident, and wording that misled. These are fixed. What it found and is left is under "Noticed".

[Heimr](https://pypi.org/project/heimr-ai/) 0.1.0 ran on the login cascade and the full pool, in a container without network. It reports nothing that Redthread misses: totals and percentiles per label, with user actions and requests in one table and a row for each order ID, and a number of anomalies without times. It names no cause, no cascade and no period, and calls both runs failed.

### The check on real tests

It ran twice and didn't pass, so the rules stay as they are until Ahmed decides. The list is in the notes folder of the sessions. The false incidents are within the limit. What a run of these tests has and no incident says:

- **A user action that is over its limit all the time, but runs rarely.** Its own best counts as normal, and a window holds too few samples. The verdict of the run shows it.
- **Errors spread over several requests,** each with fewer than 3 failures in a window.
- **Failures that all take the same long time.** No rule looks at how long failures take.

## Noticed, not done

- **A slow first minute** with too few samples is only seen when it breaks a limit.
- **A drift of 15% over the whole run** isn't found when the limits are loose.
- **Rates are cut, not rounded,** when they are printed.
- **`EDGE` and `NAMED`** in `limits.rs` have no test on both sides. They only decide what is grouped and named.
- **A failed user action with "Generate parent sample"** stays without a cause when the results don't hold its requests. JMeter seems to leave them out of CSV files. The check on real tests will show whether that matters.
- **A JTL without thread names** shows a login cascade as an outage, because nothing says which rows needed the login.
- **A ramp-up of a few users with a minute or more between them** looks like one step per user, by the definition of a level.
- **Two JTLs of which only one has the active threads** show only the users of that one.
- **Two JTLs with the rows of one thread scattered over both** can swap requests of the same name, because each file is matched on its own. Injectors don't write such files.
- **Labels with a credential in free text,** such as `Authorization: Bearer …` or JSON, keep it. `clean_label` only knows forms like `token=…`.
