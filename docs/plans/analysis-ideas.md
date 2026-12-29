# Analysis ideas. What a run says without anyone asking

Status: draft

## Goal

A performance engineer uploads everything they gathered. Before they start to look, Redthread already says what stands out, how sure it is and what would speak against it. No AI is needed. These are Ahmed's six ideas, each cut to its smallest useful version.

## What is there

- **Results.** Each request has its start, time, code, message, thread, thread group, load generator, active threads, size, latency and connect time. A pod, a cluster or the address isn't kept.
- **Load generator.** JMeter names it in front of the thread name in remote mode only. Otherwise there may be one results file for each.
- **Metrics.** CSV files that can have dozens of curves. They are on the branch `metrics`, not on `main`.
- **Suggestions by an algorithm.** Reconcile has them, on the branch `parts/reconcile-and-plugin`.
- **Incidents.** They only exist once the limits of the campaign are confirmed.
- **`testgen`.** Runs of 20 minutes with 2 to 4 s of pause between requests.

## The parts

Each is one pull request. The order is by use for a performance engineer. The hours are a budget from the first line of code to the merge.

| # | Part | Afterwards, a performance engineer can read | Idea | Code | Tests | Review, merge | Hours |
|---|---|---|---|---|---|---|---|
| 1 | [Hidden limit](#1-hidden-limit) | "Stops at about 9 requests per second, from about 40 users" | 1 | 0.9 | 0.5 | 0.6 | 2.0 |
| 2 | [Hypotheses from failures](#2-hypotheses-from-failures) | "Something gives up after a fixed time", as a suggestion on the board | 6 | 1.0 | 0.4 | 0.6 | 2.0 |
| 3 | [Metrics that moved](#3-metrics-that-moved) | "2 of 40 metrics left their usual range when the login got slow" | 6 | 0.6 | 0.4 | 0.5 | 1.5 |
| 4 | [A metric that is full](#4-a-metric-that-is-full) | "db_pool_active may be full", as a suggestion on the board | 6 | 0.9 | 0.5 | 0.6 | 2.0 |
| 5 | [What the slow ones share](#5-what-the-slow-ones-share) | "94% of the slow ones came from load generator B, which sent 50% of all" | 2 | 0.9 | 0.5 | 0.6 | 2.0 |
| 6 | [Time split](#6-time-split) | "Of 1.8 s, 1.6 s were waiting for the first byte" | 3 | 0.6 | 0.4 | 0.5 | 1.5 |
| 7 | [Regular spikes](#7-regular-spikes) | "Slow every 2 minutes, 9 times" | 5, 2 | 0.75 | 0.5 | 0.5 | 1.75 |
| 8 | [Noise floor](#8-noise-floor) | "The baseline alone moved by 6%, so smaller differences mean nothing" | 4 | 0.5 | 0.5 | 0.5 | 1.5 |
| 9 | [Slow drift](#9-slow-drift) | "Rose steadily from 210 to 270 ms in 18 minutes" | 5 | 0.5 | 0.25 | 0.5 | 1.25 |
| 10 | [A property the tester records](#10-a-property-the-tester-records) | "90% of the slow ones came from pod app-7f" | 2 | 0.9 | 0.5 | 0.6 | 2.0 |
| 11 | [Hypotheses from the clues](#11-hypotheses-from-the-clues) | "A scheduled job may slow it down", as a suggestion on the board | 6 | 0.5 | 0.5 | 0.5 | 1.5 |

**Total: 19 hours.** After part 8 (14.25 hours) every idea has a first version. That is the place to stop and look.

**Two sessions side by side**

| Session | Parts, in this order | Hours | Mostly touches |
|---|---|---|---|
| A | 1, 5, 6, 7, 9, 10 | 10.5 | `crates/analysis`, `crates/testgen`, the box on the run page |
| B | 3, 2, 4, 8, 11 | 8.5 | `crates/core/src/board`, `crates/service`, metrics on the run page |

- 3 and 4 need `metrics` on `main`. 2 needs `parts/reconcile-and-plugin` on `main`. If neither is there, B starts with 8.
- 4 needs 2. 10 needs 5. 11 needs 1, 2, 5, 7 and 9.
- **Shared by both:** `RunPage.tsx` (one line each), `en.json`, generated types, and `CALCULATION` in `result.rs`. Whoever merges second takes the next number.

## Rules for all parts

- **The box "Worth a look"** on the run page, under the phases, comes with part 1. It holds a list of clues. Each says what was seen with its numbers, how sure it is (low, medium or high) and what would speak against it. Without a clue there is no box.
- **Silence is the default.** A clue needs a large difference, enough samples and enough time. No test of significance: with so many samples everything passes one.
- **Per request.** User actions are left out, because they hold their requests. Where requests are put together, each is first measured against its own usual time.
- **Never "because".** The box says "at the same time", "came from" and "may".
- **Thresholds** go to `crates/analysis/src/limits.rs`. They come from made-up runs, so real ones may move them.
- **Clues** are typed values in the result, in `crates/analysis/src/clues.rs`. The sentences are in `en.json`. A new kind of clue raises `CALCULATION`, so older runs are analyzed again by the hourly job.
- **Made-up runs.** Part 1 adds `troubled(trouble, seed)` to `testgen`, beside `twisted`. New faults go there and not into `Scenario`, so no expected file changes. Each part also stays silent on the clean run.

## In scope

### 1. Hidden limit

**Goal:** see that something is full, and from how many users on. **In:** two levels of the run are compared, or without a second level two parts of the ramp-up: 60 to 80% of the users against 95% and more. Each needs 60 s and 200 requests. The clue comes when all of this is true:

- At least 20% more users, but less than 5% more requests per second.
- Response times explain it: users divided by requests per second is the time each user needs for one request, pause included. At least 70% of its rise must come from the response time. This keeps a test silent that is paced by a timer.
- Less than 5% of the requests fail in both.

**Sure:** medium. **Against it:** "The load generator can be the limit too. Check its CPU, or repeat with a second one." **Out:** what is full, how many run at once, the scalability curve, a limit for each thread group, a mark in the chart. **Files:** `crates/core/src/analysis.rs`, `crates/analysis/src/` (`clues.rs` new, `hidden_limit.rs` new, `result.rs`, `limits.rs`), `crates/testgen/src/` (`lib.rs`, `simulate.rs`), `web/src/ui/` (`CluesBox.tsx` new, `RunPage.tsx`), `en.json`. **Scenario:** new, "ceiling": the three steps of `load-only`, where response times grow so that throughput stays flat from 30 users on.

- [ ] The ceiling gives one clue, with the throughput within 10% of the simulated one (`crates/analysis/tests/clues.rs`).
- [ ] `load-only`, where times rise but throughput does too, gives none (same place).
- [ ] A made-up run of the same steps, paced so that throughput stays flat while times rise by 20 ms, gives none (same place).
- [ ] The run page shows the sentence, how sure it is and what speaks against it (`run-results.spec.mjs`).
- [ ] A run without a clue has no box (`run-results.spec.mjs`).

### 2. Hypotheses from failures

**Goal:** the board already has a first idea when the engineer opens it. **In:** "Put on the board" and Reconcile also run rules over the incidents. A rule suggests one card: a hypothesis with a `causes` link to its symptom. A person accepts or denies it like one from an AI. The text says what was seen, "What would settle it" says what would speak against it, and the suggestion says how sure it is.

| Seen | Hypothesis | Sure | What would settle it |
|---|---|---|---|
| Most failures took the same time (`timeouts`) | Something gives up after a fixed time | High | Whose timeout has this value: JMeter, the gateway or the application? |
| At least half end with `BindException` or `OutOfMemoryError` in the code | The load generator ran out of ports or memory | High | Do they go away with a second load generator? |
| At least half are 429 | A rate limit refuses requests | High | Is there a limit for each address or user? |
| At least half are 502 or 504 | A gateway gave up on what is behind it | Medium | Does the application's log have these requests? |
| At least half are 503 | The service was overloaded or down | Low | Did it restart, or refuse because it was full? |

- The first rule that fits counts, so an incident gets one suggestion from this part. Only failures that don't go back to another one count.
- **Never twice:** a rule is quiet when a suggestion by it for this card waits, was accepted or was denied. It is found by its title and card, so titles have no numbers in them.

**Out:** rules that a user writes, taking back a suggestion when results change, joining hypotheses of several symptoms, problems from `jmeter.log`. **Files:** `crates/core/src/board/` (`hypotheses.rs` new, `incidents.rs`, `reconcile.rs`), `crates/service/src/` (`incidents.rs`, `reconciling.rs`), `crates/api/src/text.rs`, `en.json`, `crates/testgen/src/simulate.rs`. **Scenario:** new, `error-burst` with 429, 503 or 504, and with failures that all take 30 s. Existing for silence: `error-burst` with 500. *(Done without it: the tests of the rules make their incidents by hand, and the browser test turns the 500 of `login-cascade` into 504.)*

- [x] Each of the five rows gives its hypothesis on a made-up incident, and a 500 gives none (`crates/core/tests/board/hypotheses.rs`).
- [x] A 504 that always takes 30 s gives one suggestion and not two (same place).
- [x] Accepting it puts the hypothesis on the board, linked to its symptom, and one undo takes both away (`tests/incidents.rs`).
- [x] After a no, "Put on the board" again suggests nothing (`tests/incidents.rs`).
- [x] The open suggestion shows the reason (`hypotheses.spec.mjs`).

### 3. Metrics that moved

**Goal:** of many curves, see the few that matter first. **In:** the page works it out from the curves and incidents it already has. For the first incident of the list, it takes the 3 to 15 minutes that end 2 minutes before it, as long as the users were within 10% of those in the incident. The 2 minutes are left out because a cause can move first. A metric moved when it has at least 5 values there and 3 in the first 5 minutes of the incident, and each of these is outside the earlier range by more than half its width. The three that moved most come first in the box "Metrics", each with "20, before 1 to 8". A line says of how many metrics they are. **Sure:** it says no cause and makes no card. The line adds: "With many metrics, some move by chance." **Out:** choosing another incident, metrics that moved the other way later, which one moved first, delay between curves. **Files:** `web/src/ui/` (`movedMetrics.ts` new, `MetricsBox.tsx`), `en.json`. **Scenario:** existing, `pool-saturation`.

- [ ] With `pool-saturation`, the connections come first with both ranges, and CPU and memory aren't named (`metrics.spec.mjs`).
- [ ] An incident that begins in the ramp-up, without 3 such minutes before it, names none (`movedMetrics.test.ts`).
- [ ] A curve that follows the users isn't named (`movedMetrics.test.ts`).
- [ ] Without incidents, the box looks as before (`movedMetrics.test.ts`).

### 4. A metric that is full

**Goal:** the example of Ahmed: "connections in use reach their highest value and stay there 30 s before the response times rise". **In:** one more rule of part 2, for incidents about slowness or errors. It reads the metrics of the run from 15 minutes before the incident to its end. A metric is full when all of this is true:

- It stays within 1% of its highest value for 30 s and at least 3 values.
- That begins at most 5 minutes before the incident, or with it, and still lasts when the incident begins.
- In the 3 minutes before, with users within 10%, it stayed under 90% of that value.

At most two metrics for an incident, the one that filled last before it first. The title is "{metric} may be full". The text gives the value and how long before the incident it was reached, or "at the same time" when the difference is less than the time between two values. **Sure:** medium, or low when it isn't clearly earlier. **What would settle it:** "Slow requests also fill a pool. Do requests wait for a free one? Does a higher limit make them fast again?" **Out:** knowing the real limit of a pool, names and units, metrics that are at 0 or fall, the curve as evidence (the button for it is there). **Files:** `crates/core/src/board/hypotheses.rs`, `crates/service/src/` (`metrics.rs`, `incidents.rs`, `reconciling.rs`), `en.json`. **Scenario:** existing, `pool-saturation`.

- [ ] `pool-saturation` with its metrics gives one suggestion that names the connections (`tests/incidents.rs`).
- [ ] CPU and memory of the same file give none (same place).
- [ ] A counter that only ever rises, and a metric that is always at its highest, give none (`crates/core/tests/board/hypotheses.rs`).
- [ ] Metrics that are uploaded after the first "Put on the board" give the suggestion at the second one (`tests/incidents.rs`).

### 5. What the slow ones share

**Goal:** see that the problem is one load generator or a few users, and not the application. **In:** slow requests are compared with all others of the same request in the same time. The time is that of each incident, up to ten, and the longest level of the run, which also works without limits. A request is slow when it takes longer than 90% of the same ones outside the incident, or for a level longer than 90% of all in it. In an incident about errors, the failed ones take their place.

| Property | Where it comes from |
|---|---|
| Load generator | The thread name, in remote mode |
| Results file | When a run has several |
| A few users | The three threads with the most slow ones |

The clue comes when one value has at least 60% of the slow ones, 30 points more than its share of all, with 50 slow ones or more, and that in both halves of the time. A time gives one clue at most, for its worst request. **Sure:** high for a load generator or file, medium for users. **Against it:** "Does this load generator run the same scenario, from the same network?" or "Do these users have other test data?" **Out:** code and size (the failure itself, not what it shares), new connections (JMeter opens one after a failure), two properties together. Time comes in part 7, pod and cluster in part 10. **Files:** `crates/analysis/src/` (`clues.rs`, `shares.rs` new, `result.rs`, `limits.rs`), `crates/core/src/analysis.rs`, `crates/testgen/src/` (`output.rs`, `simulate.rs`), `CluesBox.tsx`, `en.json`. **Scenario:** new, "one slow load generator": the clean run with two names in front of the threads, and one of them three times slower. New, "three slow users", with `Fault.threads`.

- [ ] One slow load generator is named, with its share of the slow ones and of all (`crates/analysis/tests/clues.rs`).
- [ ] The same as two files without names gives the file (same place).
- [ ] Three slow users are named as such (same place).
- [ ] `error-burst` and `pool-saturation`, which hit everyone, give none (same place).
- [ ] The run page shows the clue without confirmed limits (`run-results.spec.mjs`).

### 6. Time split

**Goal:** know whether to look at the network, the application or the size of the answer. **In:** a box "Where the time goes" on the run page, for the five requests that took the most time altogether. Each has one bar with three parts of its average: connecting (Connect, with TLS), waiting for the first byte (Latency without Connect) and after the first byte (the rest). Averages, because percentiles of parts don't add up. Only requests that worked count. **Silent:** without the columns, and for a request where over 5% have no latency, such as JDBC and scripts. **Against it,** in the box: "After the first byte also holds redirects and the files inside a page. Waiting also holds the network." **Out:** user actions, the split during an incident, percentiles, connections that were kept. **Files:** `crates/analysis/src/` (`time_split.rs` new, `result.rs`), `crates/core/src/analysis.rs`, `crates/testgen/src/simulate.rs`, `web/src/ui/` (`TimeSplit.tsx` new, `RunPage.tsx`), `en.json`. **Scenario:** new, "large answers": one request takes a second longer after its first byte.

- [ ] The request with the large answer has its extra second in the third part (`crates/analysis/tests/clues.rs`).
- [ ] The three parts add up to the average in the table, to the millisecond (same place).
- [ ] A file without `Latency` or `Connect` has no box (same place).
- [ ] The run page shows five bars at most, with their numbers as text (`run-results.spec.mjs`).

### 7. Regular spikes

**Goal:** see "every x to y seconds", which points to a scheduled job. **In:** on the longest level, every 10 s are looked at with all requests together. A request counts as slow at 3 times its own median and 50 ms above it. A spike is a stretch of up to 60 s in which at least 20% are slow, of 10 or more. The clue needs 5 spikes, and gaps between their starts that are all within 10 s or 10% of the middle one, whichever is more. It gives the gap as a range, the number of spikes and the first time.

**Silent** when 20% more requests start in the spikes than between them, because then the test makes the waves itself. Fewer is normal: users wait while the server is slow. **Sure:** medium, high from 10 spikes on. **Against it:** "Does a job, a cleanup or a backup run at these times? Does the script send in waves?" **Out:** gaps under 30 s, two rhythms at once, spikes in errors or metrics, full hours, marks in the chart. **Files:** `crates/analysis/src/` (`rhythm.rs` new, `clues.rs`, `result.rs`, `limits.rs`), `crates/core/src/analysis.rs`, `crates/testgen/src/lib.rs`, `CluesBox.tsx`, `en.json`. **Scenario:** new, "every two minutes": the clean run, five times slower for 10 s every 2 minutes.

- [ ] It gives one clue with a gap of 120 s, give or take 10 s, and the right number of spikes (`crates/analysis/tests/clues.rs`).
- [ ] The same number of spikes at uneven times gives none (same place).
- [ ] Four spikes give none (same place).
- [ ] `error-burst`, `pool-saturation` and the clean run give none (same place).

### 8. Noise floor

**Goal:** know whether 4% slower means anything. **In:** the longest level of the baseline is cut into five equal parts. How far the median of a request moves between them is what it does on its own. "Against the baseline" then says two things:

- One line: "Within the baseline alone, a typical request moved by 6%. Smaller differences mean nothing, and two whole runs usually differ by more."
- Beside a listed difference that is smaller than what its request moved alone: "May not be real: it moved by 31% within the baseline."

It never hides a difference or changes a verdict, because it is only a lower bound. **Silent:** without a level of 5 minutes, with fewer than 30 samples in a part, or when no request has enough. **Out:** repeated runs that a person marks as the same test, which is the real noise floor. Error rates. The noise of the newer run. **Files:** `crates/analysis/src/baseline.rs`, `crates/core/src/analysis.rs`, `web/src/ui/AgainstBaseline.tsx`, `en.json`, `crates/testgen/src/lib.rs`. **Scenario:** new, "restless baseline": one request is 60% slower for half the level. The run after it is 60% slower in it all the time, so the difference is about 30%.

- [x] With it, the difference of that request has the note (`crates/analysis/tests/noise.rs`).
- [x] `regression` against the clean run keeps its difference without a note (same place).
- [x] The line has the middle value of all requests with enough samples (same place).
- [x] A baseline with a short level has no line (same place).
- [x] The run page shows the line and the note (`run-results.spec.mjs`).

### 9. Slow drift

**Goal:** see in a long test that it gets slower and slower, without any moment where it broke. **In:** the longest level, if it has 15 minutes or more, in six equal parts of 50 samples each or more. A request drifts when its median rises by 10% and 20 ms from the first to the last, at least four of the five steps go up, and no step has more than 40% of the rise. One clue names the request that rose most and how many others drift. **Sure:** medium, low under 60 minutes. **Against it:** "The test may fill the database itself. Does it start slow again after a restart, or with the same data?" **Out:** falling times, drift of errors or metrics, how long until a limit breaks. **Files:** `crates/analysis/src/` (`drift.rs` new, `clues.rs`, `result.rs`, `limits.rs`), `crates/core/src/analysis.rs`, `CluesBox.tsx`, `en.json`, `crates/testgen/src/lib.rs`. **Scenario:** new, "drift": response times climb evenly to twice the usual over the 20 minutes.

- [ ] It gives one clue with both values within 10% of the simulated ones (`crates/analysis/tests/clues.rs`).
- [ ] `pool-saturation`, which climbs and then stays, gives none (same place).
- [ ] The clean run gives none with 20 seeds (same place).

### 10. A property the tester records

**Goal:** "from one pod" or "from one cluster". JMeter doesn't know them. A tester can save them: an extractor reads the name from a header of the answer, and `sample_variables` writes it as an extra column. **In:** the first column of a CSV that JMeter doesn't write itself is kept with each row, and becomes one more property in part 5. A clue with it only looks at requests that worked. The script page isn't changed; the box says once, when part 5 finds nothing and the column is missing, how to record a pod. **Silent:** with more than 50 different values, for empty ones, and for a column whose name looks like a password, token, secret or key, which isn't kept at all. **Sure:** medium. **Against it:** "Without a default value in the extractor, a request can carry the pod of the one before." **Out:** more than one column, choosing it, XML results, the address, failed requests. **Files:** `crates/ingest/src/jtl/` (`mod.rs`, `columns.rs`, `csv.rs`), `crates/analysis/src/` (`rows.rs`, `tables.rs`, `query.rs`, `shares.rs`), `crates/testgen/src/output.rs`, `en.json`. **Scenario:** new, "one slow pod": a column `pod` with three values, one of them three times slower.

- [ ] The slow pod is named with its share of the slow ones and of all (`crates/analysis/tests/clues.rs`).
- [ ] `error-burst` with the same column gives none (same place).
- [ ] A column with a different value in every row gives none (same place).
- [ ] A column `authToken` is in no stored row (`crates/analysis/tests/rows.rs`).
- [ ] A file without extra columns is read as before (`crates/ingest/tests/`).

### 11. Hypotheses from the clues

**Goal:** what the box says also reaches the board, where it can be confirmed or ruled out. **In:** four more rules of part 2. A clue becomes a suggestion only when a symptom of the run overlaps its time, and it is linked to the one that overlaps most. Otherwise it stays in the box.

| Clue | Hypothesis | Sure |
|---|---|---|
| Hidden limit | Something is full: a pool, the CPU or the load generator | Low |
| One load generator or file | The load generator is slow, not the application | Medium |
| Regular spikes | A scheduled job slows it down | Medium |
| Slow drift | Something fills up during the test | Low |

"What would settle it" is what speaks against the clue. **Out:** joining a clue with a metric, rules for pods and users, answers by an AI. An AI already sees the suggestions on the board. **Files:** `crates/core/src/board/` (`hypotheses.rs`, `incidents.rs`), `crates/service/src/findings.rs`, `en.json`. **Scenario:** those of 1, 5, 7 and 9.

- [ ] Each clue with a symptom at its time gives its hypothesis, linked to that symptom (`crates/core/tests/board/hypotheses.rs`).
- [ ] The same clue without a symptom at its time gives none (same place).
- [ ] An incident with a rule of part 2 and a clue gets both, and none of them twice (same place).

## Out of scope

AI, other pages, the report, exports, new colours or libraries, and tests of significance. What is under "Out" and useful becomes one line in `docs/later.md` with its part.

## Checks

`just check` and the browser tests in Chromium run on the Mac before each pull request, with one review for each. The heavy set runs once, after the last part.

## Decided for Ahmed

- **Eleven parts, not six.** Ideas 2, 5 and 6 don't fit into 2 hours each. Every part does.
- **Clues are on the run page, hypotheses on the board.** A clue is something measured. Only a possible cause becomes a card, and only as a suggestion.
- **"Which metrics moved" is a list and no hypothesis.** With many curves, some move by chance.
- **The noise floor is a lower bound from one run.** The real one needs the same test twice and a person who says so.
- **Pods need an extra column.** No results file has them otherwise.
- **Nothing in [decisions.md](../decisions.md) changes.** An algorithm may already suggest.

## Rejected

- **Address, code and size as properties:** they go with the request, or are the failure itself.
- **New or kept connection as a property:** JMeter reconnects after a failure, so it is often a consequence.
- **"Cold caches" from slow ramp-ups:** every ramp-up has logins and first connections, so it would always say it.
- **"Something they share" when most requests are slow:** true, and no help.
- **"The server, not the network" from the time split:** waiting holds both.
- **Any warning in `jmeter.log` as the load generator's fault:** failures of the application are logged there too.
- **How many requests run at once, from the hidden limit:** four pools of 50 look like one of 200.
- **Correlation of all metrics with response times:** under load everything rises together.

## Docs to fix

`pipeline.md` (clues, columns, noise floor), `domain.md` (what an algorithm suggests), `mcp.md` (the new column, part 10), `later.md`, `tasks.md`.

## Risks and assumptions

- The thresholds were only thought through, never run. If a scenario contradicts one, change the threshold and say so. Never bend the scenario.
- Parts 1, 2, 4, 5 and 10 use the full 2 hours. If one runs over, drop its last criterion on the page, not a case of silence.
- Without remote mode, one file for each load generator or a recorded column, part 5 can only find a few users, and part 10 nothing.
