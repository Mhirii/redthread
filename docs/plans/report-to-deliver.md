# A report that goes to the client as it is

Parts G, H, I, J and K, for `main` d9fafc46 with part D ([capacity-releases-imports.md](capacity-releases-imports.md)) on it. Each takes at most 2 hours from start to merge. All examples are made up.

| Part | What | Needs |
|---|---|---|
| H | A verdict in words for each run | D |
| I1 | Less noise in the client's results | nothing, but touches the same files as H |
| I2 | Less noise on the run page and the cards | nothing |
| I3 | One finding for all scenarios, and the share of users | nothing, but touches the same files as H |
| G | "Failed as a result" under the right problem | nothing, but touches the same files as I1 and I2 |
| K | What is still wrong on the slides | H, I1 and G, because it changes their sentences |
| J1 | At most 10 cards in a fan | nothing, but touches the fan's texts like G |
| J2 | Requests under their user action | J1 |

## H. A verdict in words for each run

**Goal:** whoever reads only the summary knows for each run whether the limits were met, by how many user actions, and what that means for what the run was meant to find out.

**Before**

```
Load test: 7 of 12 user actions kept their limits and 2.3% of requests failed.
```

**After**

```
Load test: limits not met. 5 of 12 checked actions went over a limit, and 2.3% of requests failed.
The application didn't handle this load, up to 500 users, within the agreed limits.
Kept its limits up to 300 users and 31 requests/s. At 500 users, Checkout and 2 more went over.
```

The last line is part D's and stays as it is. The first two are one sentence of the report, so one paragraph that a person can edit.

**The verdict** is the first of these that fits:

| When | Words |
|---|---|
| `load_generator_decides` or `own_failures_decide` | can't be judged, because the load generator itself had problems |
| no limits | no verdict, because no limits were set |
| no limit could be judged | can't be judged, because there were too few samples; without any verdict: because the limits couldn't be checked |
| something is over a limit, but part D says that the limits were kept at the highest load (`AtLeast`) | limits not met over the whole test |
| something is over a limit | limits not met |
| all that was judged is kept, but part D says that a limit broke at some load (`OverLimit`) | limits met over the whole test, but not at every load |
| the same, but part D says that something was slow or failing until the end, or got slower | limits met over the whole test |
| the same, but something had too few samples, never ran, or a limit fits no step | limits met, as far as they could be checked |
| all kept | limits met |

**What it means** goes by the kind of the run, because that is the only question the app knows. Most cases say nothing more, because part D's line follows.

| Kind | When | Words |
|---|---|---|
| Load | "limits met", and part D says that they were kept at the highest load that was held, with nothing unchecked there | The application handled this load of 500 users within the agreed limits. |
| Load | "limits not met", and part D names a load at which they broke (`UpTo` or `NotAt`) | The application didn't handle this load, up to 500 users, within the agreed limits. |
| Baseline | "limits not met" | The limits were already broken in the run that the others are compared with. |
| All others | | nothing |

**Rules**

1. It counts what `Checked` in `runs.rs` counts today. That can include a request with a limit of its own, so it says "checked actions", as the summary does. When all kept them: "All 12 checked actions stayed within their limits, and 0.2% of requests failed."
2. "Handled this load" takes its users from part D's answer, never from the most users of the run. It also needs a limit for errors that was checked, or no failed request. Otherwise a run that fails quickly would be called good.
3. When only the ramp-up was slow, limits are broken over the whole test and kept at the highest load. "Not met over the whole test" and part D's line then fit together, and there is no sentence about the meaning.
4. A run that can't be judged gets no count of user actions and no meaning. The share of failed requests stays.
5. **The summary agrees with it:** `judged()` in `summary.rs` leaves out runs that the load generator decides. So "All 12 checked actions stayed within the agreed limits" and the big numbers don't speak about them. The sentence from one run to the next leaves out the user actions over a limit when one of the two is such a run.
6. The verdict alone, "Limits not met", stands again as the first sentence of the run under "Results", and under its chart on the slide. It is not in the sections of the scenarios.
7. Both versions say the same. The paragraph keeps its ID (`went`), so an update brings the new words, and a sentence that a person edited stays.
8. It never says "ready", "passed" or "failed".

**Out:** a field for the question of a test, a verdict for the whole campaign or for a scenario, colours or icons, the run page, MCP.

**Criteria**

- [x] A load test with 5 of 12 user actions over a limit says "limits not met", the 5 of 12, the share of failed requests and that the load wasn't handled.
- [x] A load test that keeps all of them at its only level says "limits met" and that the load was handled, with the users of part D's line.
- [x] With 40% failed requests and only a limit for p90, it says "limits met" and nothing about handling the load.
- [x] A run that is only over its limits because of the ramp-up says "limits not met over the whole test", and nothing about handling the load.
- [x] Without a level that was held, nothing is said about handling the load.
- [x] A step with limits that never ran makes it "as far as they could be checked".
- [x] A run whose log says "out of memory" and the run before it are compared without their limits.
- [x] A stress test says "limits not met", and its next sentence is the one of part D.
- [x] A run whose log says "out of memory" says that it can't be judged, although all its limits were kept, and the rest of the summary doesn't say that they were.
- [x] A run that keeps its limits as a whole and breaks one at its highest load says "but not at every load".
- [x] The Markdown and the slides have the same words, and the slide with the chart has the verdict below it.
- [x] The report page in all three themes and at 375 px, against `design/`.

**Tests:** one table in the tests of the writer, with a run for each row of both tables above. One slide test for the line under the chart. The files in `tests/writer/expected/` and the lines in `main.rs` with "user actions kept their limits" change only in these sentences, and the pull request says so.

**Files:** `crates/report/src/{runs,results,summary,words}.rs`, `crates/report/src/slides/mod.rs`, `crates/report/tests/writer/`, `web/src/text/en.json`, `docs/report.md`.

When time gets short, rule 6 goes first.

## I1. Less noise in the client's results

**Goal:** nothing under "Results" in the client's file has to be deleted before it is sent. The internal version keeps its details.

**Before**

```
From 10:02 to 10:03, the p90 of GET /internal/session/keepalive reached 390 ms.
From 10:08 to 10:20, the p90 of POST /orders/submit reached 11.4 s.
```

**After**

```
From 10:08 to 10:20, the p90 of Submit order reached 11.4 s. 8 s is allowed.
```

**Rules.** The first is for both versions, the others for the client's only.

1. **Whose limit:** an incident joins what happened at the same time. So its sentence takes a limit only from its main sign, or from the user action around that one, and only about the same kind of trouble (`Trouble` in core: a limit for a time and a slower time are the same kind). Today it takes the first broken limit of anything in the incident.
2. **Short moments:** an incident is left out when it is about response times, breaks no limit (`Breaks::Nothing`), isn't a `Shift`, and its worst value is at most half of the lowest limit for a time that covers it. That is a limit of the request itself or of a user action around it. Without such a limit it stays, because nobody can say that it is far below. This happens before the first three are picked.
3. **Which name:** a request inside a user action isn't named. When the user action around it has a sign in the same incident with the same kind of trouble, the sentence is about that one, with its own value and limit. Otherwise it is called "Submit order (one of its requests)". This goes for incidents, "slower with more users", "too few samples" and the comparison with the baseline. The same name twice in a list is said once.
4. **Which requests keep their name:** those with a limit of their own, because the client agreed to it by name, and those outside any user action. In a run without user actions, all do, as in the tables.

**Out:** the internal version beyond rule 1, joining the sentences of several scenarios (each keeps its own values), incidents whose cards are internal (already in `docs/later.md`), the title of a group that names the wrong trouble, charts in Markdown.

**Criteria**

- [x] A slow minute with 390 ms under a limit of 8 s isn't in the client's file and is in ours. One with 7 s, and one that lasts until the end, are in both.
- [x] Login, over its limit at the same time, never takes the place of a slow request in Submit order.
- [x] No request inside a user action is named in the client's Markdown or slides, unless it has a limit of its own. The test looks for every such name of the run.
- [x] The report page and one slide looked at, in all three themes and at 375 px, against `design/`.

**Tests:** in `tests/writer/main.rs`, one run for the names and the limit, one for short moments. In `tests/reports.rs`, the client's file names the user action, and not the request in it. Expected files change only in these sentences, and the pull request says so.

**Files:** `crates/report/src/{results,names,words}.rs`, `crates/core/src/{lib,board/incidents}.rs` (only to share `Trouble`), `crates/report/tests/writer/`, `web/src/text/en.json`, `docs/{report,later}.md`.

When time gets short, the comparison with the baseline goes first, because it only names requests when no user action differs.

## I3. One finding for all scenarios, and the share of users

**Goal:** a finding about a user action says in which scenarios it was over its limit, and the table of the scenarios has no empty column. Both versions.

**Before**

```
| Scenario | User actions | Share of users |
| Buyers   | 6            | –              |

1. A lookup without an index
Submit order is slow: p90 11.4 s, and 8 s is allowed.
It also led to: Submit order is slow and Submit order is slow.
```

**After**

```
| Scenario | User actions | Share of users |
| Buyers   | 6            | 60.0%          |

1. A lookup without an index
Submit order is slow: p90 11.4 s, and 8 s is allowed.
Over the whole test, the p90 of Submit order was over its limit in 3 scenarios: Buyers 10.9 s, Partners 9.8 s and Staff 9.1 s.
```

**Rules**

1. **The same user action** in several scenarios is one whose name is the same without the number in front, because many scripts number their steps for each scenario: `B01-03 Submit order` and `P02-03 Submit order`. That is `without_number` in core.
2. **Which one:** the user action among the `affected` of the first symptom whose name, without its number, is in the title of that card. A card can be about several at once that have nothing to do with each other, and the title names the one that leads. When a person changed the title so that no name fits, there is no sentence.
3. **The sentence** comes after the first symptom, when that user action broke a limit in two or more scenarios of the card's run. The limit is one for a time or for errors, as the number on the card is. Of several, it is the one that is furthest over. The worst scenario comes first, five are named, then "and 2 more". It says only what was measured, not that the cause explains it.
4. **Equal titles:** "It also led to" names each title once, and not the one of the first symptom. Without any left, the sentence is gone.
5. **Share of users:** when the script doesn't say it, it is measured: the most users that the scenario had at one time, divided by the sum of these over all scenarios of the run. It is never mixed with planned shares in one run. Each row is still of the newest run with that scenario. When no row has a share, the column is left out.

**Out:** changing titles or texts, joining cards or causes on the board, the other symptoms of a cause, a table for each finding.

**Criteria**

- [x] A user action over its p90 limit in three of four scenarios, numbered differently in each, gives one finding with three scenarios and their values.
- [x] The same, over its limit in one scenario only, gets no such sentence.
- [x] Login, in the same card and over its limit too, isn't named in it.
- [x] A cause with three symptoms of the same title names it once, and never says "It also led to" without a name.
- [x] Shares are measured when a property sets the users. Those of one run add up to 100%, give or take the rounding. Without users in the results, the table has no such column.
- [ ] The report page and the slides of "How we tested" and a finding looked at, in all three themes and at 375 px, against `design/`.

**Tests:** in `tests/writer/main.rs`, one run with four scenarios for all of it. Expected files change only here, and the pull request says so.

**Files:** `crates/report/src/{findings,names,summary,words}.rs`, `crates/core/src/{lib,board/incidents}.rs` (only to share `without_number`), `crates/report/tests/writer/`, `web/src/text/en.json`, `docs/report.md`.

When time gets short, the measuring in rule 5 goes first: without a share, the column just goes.

## I2. Less noise on the run page and the cards

**Goal:** a run page that can be shown to someone without explaining lines about nothing, and without the login names of test users.

**Before**

```
Buyers > Refund has limits, but nothing in the results.
Buyers > Cancel has limits, but nothing in the results.
… 6 more such lines

WARN Login failed for anna.keller      12
WARN Login failed for marc.dubois      11
… 18 more such rows
```

**After**

```
8 steps with limits never ran: Buyers > Refund, Buyers > Cancel, Partners > Refund and 5 more.

WARN Login failed for …               212
```

**Rules**

1. **Steps that never ran:** one line for all of them, with three names. It stays, because a step that should have run is worth knowing.
2. **Words that change:** messages that only differ in their numbers are one today, and show the first one. The words that weren't the same in all of them now show as "…".
3. **Names without numbers:** after reading, messages of the same level that are equal but for one word become one, when that word comes right after "for", "user", "username" or "account", in capitals or not, and there are at least three different ones. That word becomes "…". Counts are added, and the first and last time and the first line are kept. This happens before the 20 most frequent are picked. Without the word before it, `sampler: 'Login'` and `sampler: 'Pay'` would become one, and which step broke would be lost.
4. **Addresses:** a word like `anna@bank.example` always becomes "…".
5. It is done where the log is read, so the page, the board and MCP get the same. Logs that were read before keep their messages until they are read again.

6. **"Error 200":** a card, and a row of the incidents on the run page, only call a code an error when it isn't 2xx or 3xx. With such a code, a check of the script failed. Then its message stands there, when there is one that isn't just "OK", and otherwise nothing.

**What stays visible:** a login name that fewer than two others share a message with, one after another word, or one with a space in it. Nobody can tell it from other text. The page of the run is for the team, and the client's file never has messages of the log.

**Out:** hiding the messages, a list of names to hide, lines of the log that someone put on the board as evidence, reading old logs again.

**Criteria**

- [ ] 12 messages with 12 different names in the same place are one row with "…" and the sum of their counts, and none of the names is in the answer of the server.
- [ ] "Took 512 ms" and "Took 498 ms" are "Took … ms", and a message that is the same each time stays as it was.
- [ ] "Connection refused", "Connection reset" and "Connection closed" stay three rows, and so do five messages that differ only in the name of a sampler.
- [ ] A failed check with code 200 shows its message on the card, or nothing, and never "Error 200". Code 500 stays "Error 500".
- [ ] Eight steps that never ran give one line with three names and "5 more". One gives one line with its name.
- [ ] The number of warnings and errors, together with "more warnings and errors", is the same as before.
- [ ] The page in all three themes and at 375 px, against `design/`.

**Tests:** `crates/ingest/tests/log.rs` for rules 2 to 4. `readResult.test.tsx` for the line, `symptom.test.tsx` for the code. Two expectations change as planned, and the pull request says so: "Took 0.0 ms for row 0" in `log.rs`, and "has limits, but nothing in the results" in `readResult.test.tsx`.

**Files:** `crates/ingest/src/log.rs`, `crates/ingest/tests/log.rs`, `web/src/ui/{SlaBars.tsx,incident.ts,readResult.test.tsx}`, `web/src/board/{look.ts,symptom.test.tsx}`, `web/src/text/en.json`, `docs/{pipeline,later}.md`.

## G. "Failed as a result" under the right problem

**Goal:** a number of later failures always names the request in which they began and how that one failed. It says no more than what was seen: this failed, and others that need it failed after it.

**Today** the analysis knows for each failure where it began (`Attributed.cause`), but an incident only keeps who failed. The report then tells the incident by a broken limit of any request in it. So a slow page gets the failures that began with a failed login.

**Before**

```
From 10:08 to 10:20, the p90 of Log out reached 9 s. 8 s is allowed. 14,269 other requests failed as a result.
```

**After**

```
From 10:08 to 10:20, the p90 of Log out reached 9 s. 8 s is allowed.
At the same time, Login failed 620 times, most often with 401 Unauthorized. 14,020 later requests that need it failed too.
```

**The rule:** the number is what goes back to one request, when that is more than half of all that failed later in the incident. Without such a request there is no number and no cause.

- "All that failed later" is what `consequences` counts today, for requests only. Guesses (`is_guess`) and outages are part of it, but never of a request's number.
- **The load generator's own failures**, and what goes back to them, are in neither. They have their own sentence already. A refused connection still counts, because the server can be the reason.
- The request must have failed itself in the time of the incident. That number and its most frequent code leave out what goes back to another failure, and what is the load generator's own.

**The sentences**

| Where | Words |
|---|---|
| Report and slides | "At the same time, Login failed 620 times, most often with 401 Unauthorized. 14,020 later requests that need it failed too." When the incident is told by this request, it begins with "It failed 620 times". Without a code, that part is missing. |
| Run page | The same facts, shorter: "Login failed 620 times with 401 Unauthorized, and 14,020 later requests that need it failed too". It replaces the line with the code and the one with "because of it". Without such a request, the line with the code stays alone. |
| Card, its list and its fan | "Failed after another failure" and "Never ran after a failure" in place of "because of it". The rows stay. A card has no sum of them and names no cause. |
| MCP | `began` comes with the incident, and its request has a name. The description of `list_incidents` says "what failed later" instead of "what it led to". |

The request has the name that the report gives it in its other sentences.

**How:** `Incident.began` is new and optional: request, own failures, code, message, later failures. It is worked out in `incident()` in the analysis. `Attributed` gets a mark for the load generator, set where the code of the first failure is known. Signs, their order, the name of the incident and `consequences` stay as they are: they decide which card belongs to an incident and what is still in trouble. `CALCULATION` goes up by one from what `main` has then.

**Out:** a name on the card's list (it needs a new field in every place that stores or compares a card), renaming or splitting an incident, a second request in which failures began, a slow request as the reason for failures, outages, the texts of the hypotheses.

**Criteria**

- [ ] Login fails while Log out is slow: the number is in a sentence that names Login and its code, and the sentence about Log out has none.
- [ ] A slow page at the same time as failed logins never gets a number, however many users it slowed down.
- [ ] 60% and 40% give only the 60%. Exactly 50% and 50%, or 40%, 40% and a guess with 20%, give no number.
- [ ] Requests without ports, and what failed after them, are in no such number.
- [ ] Report, slides and run page have the same number for the same incident.
- [ ] A run that is analysed again brings no new card.
- [ ] No text of the app or the report says "as a result" or "because of it" about later failures.
- [ ] The run page and a card with its fan, in all three themes and at 375 px, against `design/`.

**Tests:** a table by hand for the choice of the request, beside the other tests of incidents. The fixtures of the writer get `began`. One test in `web/` for the words. Tests of `consequences` pass unchanged. Expected files change only in these sentences, and the pull request says so.

**Files:** `crates/core/src/analysis.rs`, `crates/analysis/src/{cascades,codes,incidents,result}.rs`, `crates/report/src/{results,words}.rs`, `crates/report/tests/writer/`, `crates/mcp/src/{results,tools}.rs`, `web/src/ui/incident.ts`, `web/src/text/en.json`, the generated types, `docs/{pipeline,domain,script-model,report}.md`.

When time gets short, the message beside the code goes first. The code stays.

## K. What is still wrong on the slides

**Goal:** no sentence on a slide or in the report contradicts the table beside it, and none needs a file that the client doesn't have.

Already solved by other parts: failures under the wrong problem (G), a verdict for each test (H), short moments far below the limits and internal paths in sentences (I1), one finding for all scenarios and "Share of users" (I3), login names in the log and steps that never ran (I2).

| | Before | After |
|---|---|---|
| 1 | "During the whole test, the average of Submit order reached 11.4 s", with 15.4 s in the table | "Over the whole test, the average of Submit order was 15.4 s", with 15.4 s in the table |
| 2 | "21 failed requests never reached the server, because …" | "29 failed requests never reached the server, or not with everything they needed, because …" |
| 3 | "12 of 12", "actions over a limit" | "12 of 12", "actions over a limit in at least one test" |
| 4 | Column "Requests" over the number of user actions, and "3.9% of requests failed" beside "8.8%" | Column "Times run", and "3.9% of requests and 8.8% of user actions failed" |
| 5 | "5 more rows are in the Markdown file." | "10 of 15 rows are shown, those over a limit first." |
| 6 | A dashed border around every group in Detective | A solid one |

**Rules**

1. **A value of the whole test is that of the whole test.** `over_the_test` in the analysis marks a limit as broken during the whole test, but keeps the value of its worst minute or level. From now on it takes the value over the whole run.
   - For a time, that is the one of the verdict, as in the table. For errors, it is the share over the whole run without what goes back to another failure, as today, so it can be lower than in the table.
   - A limit is only marked when the value that will be told is over it. Otherwise it keeps its own time and value. How windows are joined to incidents stays as it is.
   - An incident can be shorter than such a limit in it. Then the report, the card and the run page tell the main sign with its own value, because the value of the whole test doesn't belong to those minutes.
   - The sentence for it is a new one: "Over the whole test, {metric} of {request} was {value}." All others keep "reached".
2. **Failures of the load generator** also have `BindException` in the message, when the code is 2xx or 3xx: the page came, but a part of it couldn't be asked for. A message with another code isn't looked at, because it can be the server's own. The words change with it, in the report and on the run page. Part G marks the load generator's failures by the same test, so whoever merges second uses one for both.
3. **All tests together:** with more than one judged test, the big number says "in at least one test", and so does the sentence "12 of 12 checked actions broke an agreed limit in at least one test: …". With one test, nothing changes.
4. **What is counted:** in a table of the report that has only user actions, the column "Requests" is called "Times run". A table that also has requests keeps "Requests". The sentence of each test says "2.3% of requests and 8.8% of user actions failed", when both are known and one isn't zero. That is the share in the first row of the table. It replaces the end of H's sentence.
5. **Rows that don't fit:** the new sentence stands in both versions, because the internal slides are read alone too.
6. **Detective:** the border of a group (`.problem` in `board.css`) is solid, in the same colour and width. Dashed stays for what waits for someone. `design/components.css` has the dashed line too and changes with it.

`CALCULATION` goes up by one, for 1 and 2. A run that is analysed again changes the value on cards that nobody edited.

**Out:** almost empty slides, titles with "(2)", a line for the limit in the charts, charts in Markdown, the place of "All user actions" in a table, texts that a person wrote.

**Criteria**

- [ ] A user action whose average is over its limit during the whole test has the same value in the sentence, in the table beside it, on its card and in the finding.
- [ ] One that is over it in nearly every minute, but not over the whole run, gets no "whole test", and its value stands with its time.
- [ ] A short incident with such a limit in it never has the value of the whole test beside its own time.
- [ ] A failed request with code 200 and `BindException` in its message counts as one of the load generator. With code 500, it doesn't.
- [ ] The summary of two tests says "in at least one test" twice, and that of one test never.
- [ ] No slide and no page has the words "Markdown file".
- [ ] In a table with only user actions no column is called "Requests", and in one of requests it still is.
- [ ] Four slides, the report page and a board in all three themes and at 375 px, against `design/`.

**Tests:** in the tests of incidents, one action over its limit all the time with a higher load in the middle. In `clues.rs`, one row for the code and the message. In the writer, the fixtures get both. Expected files change only in these places, and the pull request says so.

**Files:** `crates/analysis/src/{incidents,codes,result}.rs`, `crates/core/src/board/incidents.rs`, `crates/report/src/{results,runs,stats,summary,words}.rs`, `crates/report/src/slides/mod.rs`, `crates/report/tests/writer/`, `web/src/text/en.json`, `web/src/ui/incident.ts`, `web/src/theme/board.css`, `design/components.css`, `docs/{pipeline,report}.md`.

When time gets short, the share of failed user actions in rule 4 goes first, then the border.

## J. A fan with many cards

**Goal:** a stack fans out into at most 10 cards that can be read, those that matter most first, and moving over them doesn't lag. The rest is one press away.

**Today** the fan makes a card for everything in the stack. With 188, each is a sliver of a quarter of a degree. Every one has a soft shadow that is painted again when the mouse moves on, and React draws all of them again for each. The last one is dealt 6 seconds after the first.

Two parts, each at most 2 hours. J1 alone removes the lag and the slivers. J2 adds the groups.

### J1. At most 10 cards

```
[Submit order   ] [Search         ] [Pay            ]  … 6 more …  [+ 179 more      ]
[3,400 failed   ] [1,120 failed   ] [610 failed     ]              [Show all of them]
```

**Rules**

1. Up to 10 cards, nothing changes: the same cards, order and animation.
2. With more, nine show and the tenth says "+ 179 more". That counts what isn't shown, in the same way as the number under the stack.
3. **The order**, only with more than 10: files first, in their order. When something failed too, they get at most six places, or more when fewer than three failed. Then what failed, the most failures first, then what never ran the most.
4. **The tenth card opens the card itself** at its table of failures, or at its files when only those are left. The table is open with all rows, its heading is in view and has the focus. Escape goes back to the board, as always. `CardPanel` puts the focus on its first button when it was opened by key, so it has to leave it alone here. The panel already has this list, and the board and the card stay where they are. A second list over the board would be one more thing to learn and to close.
5. With more than 10 rows, the table in the panel has the order of rule 3. What the client sees and the report stay as they are (`Facts` without `short`).
6. Only the ten are in the page, and the height and the keys of the fan go by them.

**Out:** groups (J2), a search field, a fan inside a fan, drawing only the rows in view (a table of 200 short rows is no trouble), the number under the stack.

**How it is measured:** the gallery gets a card with 200 failures. Before anything is changed, a script in a browser with a window moves the mouse over its fan in 60 equal steps, once for each picture, and writes down the time between pictures. It runs again at the end. The median and the longest of both go into the pull request, from the same Mac. It isn't a test, because times differ from computer to computer.

**Criteria**

- [x] A stack of 200 puts 10 cards in the page, and the last one is dealt within 1 second.
- [x] No picture takes longer than 33 ms in that measurement, and the pull request has the numbers from before.
- [x] 12 files and 30 failures show six files, the three with the most failures, and "+ 33 more". 12 files and one failure show eight files and the failure.
- [x] "+ 191 more" opens the table with all 200 rows in view, by mouse and by key, also a second time.
- [x] Stacks of 3 and of 10 look and move as before.
- [x] The fan and the panel in all three themes and at 375 px, against `design/`.

**Tests:** a table for `hands.ts` (which cards, which order, how many are left). One browser test on the board of the demo, with a card that gets its 200 failures in the test: 10 cards, and the last one opens the table. The tests of the fan pass unchanged.

**Files:** `web/src/board/{Fan.tsx,hands.ts,PanelEvidence.tsx,CardPanel.tsx,BoardScreen.tsx}`, `web/src/state/board.ts`, `web/src/text/en.json`, `web/gallery/symptom.tsx`, `web/e2e/`, `web/src/ui/SidePanel.tsx`, `docs/frontend.md`, `design/HANDOFF.md`.

When time gets short, the order of the table goes first.

### J2. Requests under their user action

```
[Submit order   ] [Search         ] [Pay            ]  … 6 more …  [+ 60 more       ]
[14 requests    ] [9 requests     ] [610 failed     ]              [Show all of them]
[3,400 failed   ] [1,120 failed   ]
```

A card doesn't store which user action a request is in, but the result of its run does. `subjectOf` in `web/src/ui/incident.ts` already reads it there. So nothing new is stored, and it works on every board there is.

**Rules**

1. Only with more than 10 cards, and only when the result of the card's run is there. It is loaded when the mouse or the keyboard reaches a card with that many, not for the whole board. Until it is there, or when it can't be read, the fan is that of J1. A fan that is open doesn't change any more.
2. Requests of one user action are one card: the action's name, how many requests, and the sum of their failures. When none failed, it says how many never ran. One request alone stays a request, and what is outside any user action stays alone.
3. The user action's own row is the same failures once more. It isn't added, and it isn't a card of its own when its group is one.
4. The order and the nine places are those of J1, with a group's sum. "+ 60 more" counts the requests and user actions that no card stands for.
5. A group opens the panel at the table, like the tenth card, with the first row of that group in view and in focus. In the table, the rows of a group stand together, the action's own first.

**Out:** groups for the client and in the report, closing groups, a search field (all rows are in the page, so the browser finds them), a fan inside a fan.

**Criteria**

- [x] 14 requests of one user action are one card with "14 requests" and the sum of their failures, without the action's own.
- [x] A user action whose requests aren't in the list keeps its own number.
- [x] A card from an old board has groups without a new analysis.
- [x] Without a result of the run, the fan is that of J1.
- [x] The fan and the panel in all three themes and at 375 px, against `design/`.

**Tests:** more rows in the table for `hands.ts`. The browser test of J1 has two user actions with several requests.

**Files:** `web/src/board/{Fan.tsx,hands.ts,PanelEvidence.tsx,BoardScreen.tsx,backend.ts}`, `web/src/ui/incident.ts`, `web/src/text/en.json`, `web/e2e/`, `docs/frontend.md`.

When time gets short, the order inside the table goes first. A group then opens the table at its top.

## In which order, and what may collide

| At the same time | Why |
|---|---|
| H, then I1, then I3 in one session | All three change `words.rs`, `en.json` under `report.written` and the expected files. H and I1 also share `results.rs`. |
| I2, then G beside them in another one | I2 shares only `en.json`. G shares `results.rs`, `words.rs` and the expected files with I1, in another function than H |

| Between | Where | What to do |
|---|---|---|
| H and D | `runs.rs`, `words.rs`, `docs/report.md` | H starts on D's commit. It leaves D's sentences alone. |
| I1, I3 and D | `words.rs`, `docs/report.md` | Whoever merges second rebases. |
| I2 and D | `web/src/ui/incident.ts`: D's session changed how it names codes there (0466c994) | I2 starts on that commit. |
| I2 and the ZIP and failures branch | `incident.ts`, `en.json` | Whoever merges second rebases. |
| G and I1 | `incident()` in `results.rs`, `words.rs`, expected files | Whoever merges second rebases. I1 changes which sign is told, G only the sentences after it. |
| G and D, E, F | `CALCULATION`, `docs/pipeline.md` | G takes the next free number when it merges. |
| K and H, I1, G | `incidents.rs`, `codes.rs`, `results.rs`, `runs.rs`, `words.rs`, `incident.ts`, expected files | K starts when all three are merged. |
| J and G | `en.json`: the titles of the fan | Whoever merges second rebases. |
| J2 and I2, G, K | `web/src/ui/incident.ts` | J2 only shares `subjectOf`, which the others don't change. |
| E, F and the others | nothing but `en.json` and `docs/{pipeline,later}.md` | Whoever merges second rebases. |

Only G and K raise `CALCULATION`, each by one.

## Decided without asking

- **H** knows the question of a test only by the kind of the run. There is no field for it, and a person can edit the sentence.
- **H** says "limits not met", and never "ready", because whether that is enough is for a person to say.
- **H** calls a load handled only when part D measured it on a level. It is silent more often than a person would be.
- **I** became three parts. In one it would take more than 2 hours.
- **I1** calls half of the limit "far below". It was never tried on real runs.
- **I1** keeps one sentence for each scenario under "Results", because each section is read alone. The finding is where they come together.
- **I2** keeps one line for steps that never ran, because a step that should have run is worth knowing.
- **I3** fills the share from the measured users instead of removing it.
- **G** gives no number when no request has more than half. That is silent more often than today, but never wrong about the cause.
- **G** leaves the card without the name of the request. Its list then claims no cause, and says less than the report.
- **K** changes one line in `design/components.css`, because its dashed groups contradict the legend of the same board.
- **K** keeps the share of errors without what goes back to another failure, although the table counts all. Otherwise a user action would be blamed for a login that failed before it.
- **J** opens the panel for what doesn't fit, instead of a second list over the board. The list is already there, and the board stays in place.
- **J** has no search field. All rows are in the page, so the browser's own search finds them.
- **J2** reads the groups from the result of the run instead of storing them on the card. So they show on boards that exist already.
