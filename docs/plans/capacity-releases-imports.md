# How much it takes, release after release, and files from Grafana

Parts D, E and F, for `main` d495ff1f. Each takes at most 2 hours from start to merge. D is final. E and F follow in this file.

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
- `AnalysisResult` gets `capacity: Option<Capacity>` with a default, and `CALCULATION` goes to 19, so stored runs are worked out again. Until then the line is missing.
- The sentences stand once in `en.json`, under `results.capacity`. `web/src/ui/capacity.ts` and `crates/report/src/capacity.rs` fill them.
- The report says it in the summary, right after the sentence of each run, in both versions. The table has it as its first row, "How much it takes".
- When time gets short, rule 10 goes first, then rule 8.

**Out:** a forecast, a number between two loads, the users at which it broke during a climb, numbers for each scenario, a setting, a mark in the chart, a slide of its own, MCP, comparing the answers of runs.

**Criteria**

- [ ] Loads of 200, 400, 600 and 800 users where the last breaks a limit say "up to 600 users", the requests per second of that level, and the action that went over at 800.
- [ ] One level that keeps all limits says "the highest load that was held" and "It may take more".
- [ ] One level that breaks a limit says "Not at", and names no load that was kept.
- [ ] Nothing names a load that it takes without limits, without a level, without users in the results, or when the load generator's problems decide.
- [ ] A level that keeps its limits, with a detected incident until its end or a drift clue, isn't the answer.
- [ ] Over at 400 and kept at 600 says "up to 200", and that 600 was kept again. 100, 500 and 100 users, with the last one over, says "at 500 users, the highest load that was held".
- [ ] The run page, the campaign table and both versions of the report give the same load for one run, also with "out of memory" in its log.
- [ ] Pictures of the page and the table in light, dark and at 375 px, where the page doesn't scroll to the side.

**Tests:** made-up phases in `capacity.rs`, one for each row above. One stepped run from `testgen` (`LoadOnly`) through `Run::result`, with a limit that only its last step breaks. One test for the words in `web/` and one in the report.

**Files:** new `crates/analysis/src/capacity.rs`, `web/src/ui/capacity.ts`, `crates/report/src/capacity.rs`. Changed `crates/core/src/analysis.rs`, `crates/analysis/src/{lib,phases,result}.rs`, `crates/report/src/{lib,runs,words}.rs`, `crates/service/src/{incidents,reports}.rs`, `web/src/ui/{RunPage,RunsTable}.tsx`, `web/src/ui/trustOf.ts`, `web/src/text/en.json`, the generated types, `docs/{pipeline,report}.md`.

**Decided:** the sentence says "kept its limits up to" instead of "up to", because nothing between two loads was measured. A run whose lowest load fails says "Not at 500 users" and not "less than", because nobody tried less.
