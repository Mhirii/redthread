# Trust, the chart on the board, and slides

Status: approved. Parts 1, 4 and 5 are done. Three ideas in five parts, each at most 2 hours from the first line of code to the merge, with tests, one review and the pull request. Written against `main` at `301d75dc` and the open branches of tonight.

| Part | | Hours | Needs on `main` |
|---|---|---:|---|
| 1 | Users counted once, and what the load really was | 2.0 | nothing |
| 2 | Can this test be trusted? | 1.25 | 1, `run-page`, and the clues of `pages` |
| 3 | The whole test above the board | 1.75 | `run-page` |
| 4 | PowerPoint: the file with its text and tables | 2.0 | nothing |
| 5 | PowerPoint: charts and pictures | 2.0 | 4 |

9 hours, or 5 with two sessions side by side: A takes 1, 2, 3 (analysis, run page, board), B takes 4, 5 (report). They share only `en.json` and `docs/later.md`. **For every part:** `just check`, and the browser tests of the pages it touches. Text in `en.json`, sizes and colours in the token files. Existing tests keep what they prove. A document that changes is in the same pull request. No new library.

## Part 1: users counted once, and what the load really was
**Goal.** The number of users is right, also when a results file already holds the total of several load generators. Phases, hidden limit, baseline and report all use this number.

**Today.** `Run::threads` (`crates/analysis/src/run.rs`) adds up `allThreads` of every load generator in a file, because JMeter counts the threads of its own machine only. In some merged files each row already holds the total. A script tells the load generators apart by their thread names, so the total is then added once for each of them.

**How to notice it.** Thread names say how many threads there really were. A thread is there from its first row to its last. Take the 10 s with the most threads in the file, among those with two or more load generators: that many is `D`. `A` is what one load generator says in `allThreads` at that time.
- In JMeter's own files, `A` is near the threads of that one load generator. In a file with totals, `A` is near `D` for **every** load generator.
- So a file holds totals when every `A` is between 90% and 110% of `D`. In JMeter's own files two load generators can't both have 90% of all threads.
- Then the largest number in each 10 s counts, not the sum, for the whole test and for each thread group. All other files are counted as today.

**Scope**
- The rule, inside `threads`. It needs no phases, because these are made from its answer.
- A new field `load` in `AnalysisResult`, empty for older results: load generators, whether totals were counted once, planned users, most users in any 10 s, and the share of time without a request.
- **Planned users:** the most threads that the main groups have at once by their own schedule, not cut to what really ran, times the load generators, because each runs the whole script. When a property sets the load, it is the default of the script and marked as such. Not known without a script, when loops end the test, or when groups or files run one after the other.
- **Pauses:** of the time that threads are there, the share in which they have no request running. A thread is known by file, load generator and name. Not known when the file has only user actions, because these hide what is inside.
- `CALCULATION` goes up by one, so stored runs are worked out again. "Users of merged results" leaves `docs/later.md`, and `docs/pipeline.md` gets the rule.

**Out of scope.** Several files that each hold the total of all, the same results uploaded twice, asking a person.

**Acceptance criteria**
- [x] One file of two load generators with totals gives the same users as the two separate files, for the test and for each group.
- [x] The same file with JMeter's own numbers gives the users it gives today. Both also hold with 90% and 10% of the users.
- [x] Two load generators plan twice the threads of the script. A run that was stopped in its ramp-up still has its full plan.
- [x] Without pauses the share is under 5%, and with pauses of 2 to 4 s it is over 30%.

**Tests.** `crates/analysis/tests/threads.rs` already joins two runs into one file; it also writes the totals into it. testgen gets `Trouble::NoPauses`. **Files.** `crates/analysis/src/{run,phases,result}.rs`, new `load.rs`, `crates/core/src/analysis.rs`, `crates/testgen/src/{lib,simulate}.rs`, generated types, the two documents. **Hours.** Rule 0.75, plan and pauses 0.5, tests 0.4, review and pull request 0.35.

## Part 2: can this test be trusted?
**Goal.** One line on top of the run page says whether the numbers can be used, and why not. It is about the test, never about the application.

**Scope.** Under the sentence of the run page, one of these. Opened, it lists the reasons and what wasn't checked, such as "no JMeter log".
- "Don't rely on these numbers: …" with a strong reason. "Read these numbers with care: …" with others only.
- "Nothing found that speaks against this test." Never "trusted", and never green.

| Reason | From | Strong |
|---|---|---|
| The load generator ran out of memory or ports, or was lost | JMeter log, `own_failures` | yes |
| "412 of 500 planned users" | `load`: most users below 90% of the plan, which no property can change | below 50% |
| One load generator stands out | clue `Shared` by load generator | no |
| Users make almost no pauses | `load`: under 5% | no |
| Too few requests to judge some limits | verdicts with `too_few` | no |
| No script, so names and load are guessed | `grouped_by` | no |

Two notes in the list are no doubts: "The file already held the total of 2 load generators, so users were counted once", and "The script plans 500 users unless a property says otherwise, and 412 ran". The notice `OwnFailures` goes, because the line says it.

**Out of scope.** The board, the report, MCP, a score, overruling it, answers of half the size, the same test data for everyone.

**Acceptance criteria**
- [ ] Out of memory in the log gives "Don't rely on these numbers", and the reason leads to the log.
- [ ] The clean run says that nothing was found, and that no log was there to check.
- [ ] An older result without `load` says that users and pauses weren't checked, and the line changes when the log is read after the results.

**Tests.** Unit tests of one pure function, `trustOf(result, files)`, with both sides of each row. One browser test. **Files.** New `web/src/ui/{trust.ts,Trust.tsx}`, `ui/{RunPage,Happened,RunResults}.tsx`. **Hours.** 0.75 code, 0.25 tests, 0.25 review and pull request.

## Part 3: the whole test above the board
**Goal.** Pick one run in the top bar, and see the whole test with its problems before reading any card.
**Scope**
- A strip between the bar and the board: phases, users, the p90 of the main action with its limit, failures, and a bar for each symptom. It is the `PhaseChart` of the run page, exported, with `full` and with the low form that `RunChart` has.
- The bars come **from the cards**, not from the incidents: accepted symptoms of this run with a time, under their own title. So a renamed card, or one that a person added, is there too.
- Three bars in the order of time, then "and 9 more", which opens the full list. Pressing a bar opens its card, and an opened symptom lights its time in the chart.
- `RunChart` gets one optional prop, `onSpan`, which makes its bars buttons that a screen reader finds. Without it, nothing changes on the run page.
- A button closes the strip, kept in this browser. "All runs" has none.

**Out of scope.** Two runs in one chart, moving phases here, small charts in cards. Viewers get no strip: they may not see numbers of whole runs.

**Acceptance criteria**
- [ ] Each accepted symptom of the run with a time has a bar or is in "more", and none of another run.
- [ ] A bar opens its card by mouse and by keyboard. At 1440 × 900 the strip takes at most a third of the height.
- [ ] A viewer sees no strip, and the page asks for no analysis. A run without results has one line instead of a chart.

**Tests.** A unit test from cards to bars, a browser test that picks, presses and closes. **Files.** New `web/src/board/RunStrip.tsx`, `board/{BoardScreen,LiveBoard}.tsx`, `ui/{RunChart,PhasesBox}.tsx`, `docs/frontend.md`. **Hours.** 1.1 code, 0.35 tests, 0.3 review and pull request.

## Part 4: PowerPoint, the file with its text and tables
**Goal.** "Download report" gives slides that a performance engineer can hand over after a look.

**Who writes the file.** Our own code in `crates/report`, with the crate `zip` (MIT), which the workspace already has. A PowerPoint file is a zip of XML files, and we need few kinds of slide. PptxGenJS (MIT) runs in the browser: the report would be put together a second time there, and no agent could ever ask for the file. `ppt-rs` is the way out if our own file causes trouble; its licence is still to be checked. **The first 45 minutes** make one small file and open it in PowerPoint. If it wants to repair the file and the reason isn't found by then, stop and ask.

**Scope.** "Markdown" or "PowerPoint" in the download dialog; the rest of the dialog stays. Both files are written from the same `Report`. The slides: **title** (campaign, project, "Internal" on ours), **summary** with the verdict, **one for each run** with its sentences and the table of the whole run, **one for each finding**, **recommendations**.
- Real tables, with broken limits red and bold. At most 10 rows, those over a limit first, then "14 more in the report".
- A slide has a fixed number of lines, counted by characters. The rest goes to a second slide, "(2)". Letters never get smaller.
- Real title and text fields on one plain master, so a team can put its own design on it. The neutral colours of `deck.css`, and a typeface that every computer has.

**Out of scope.** PDF, the team's template, a preview, before and after, speaker notes. Slides for scenarios and "How we tested" were too, until the review showed that a run of two scenarios looks clean without them, and that nothing names the time zone.

**Acceptance criteria**
- [x] The file opens in PowerPoint without a repair, with the slides in this order.
- [x] Each sentence of the summary, the results of whole runs, the findings and the recommendations in the Markdown file is on a slide.
- [x] The client's slides have no sentence, name or number that the client's Markdown file doesn't have.
- [x] With 30 actions and long names, no slide has more lines or rows than allowed, and a look by hand finds nothing cut off.

**Tests.** Read the made file back: sound XML, also with `<` and `&` in names, every reference leads to a part, and the text is that of the report. **Files.** New `crates/report/src/slides/`, `crates/report/Cargo.toml`, `crates/service/src/reports.rs`, `crates/api/src/reports.rs`, `ui/ReportFileDialog.tsx` and what calls it, `docs/{report,decisions}.md`. **Hours.** 1.45 code, 0.3 tests, 0.25 review and pull request.

## Part 5: PowerPoint, charts and pictures
**Goal.** Each run shows its chart, and each finding its evidence. **Scope**
- **A real PowerPoint chart**, not a picture: sharp, can be restyled, and nothing has to draw it. Users on the left, average response time on the right, over the time of day. Time that is left out is a gap, so that the averages match the table.
- At most 300 points. A longer run gets wider steps: the most users in each, and the average over all its samples.
- The chart of a run gets a slide of its own, before its table.
- A finding shows the first screenshot among the evidence of its cards. Without one, it shows the chart of its first symptom's run, and names the time. Only cards that this version may show count, by the same `Sight` as the text. **If time runs out,** the charts ship and the screenshots go to `docs/later.md`.

**Out of scope,** each a line in `docs/later.md`: editing the numbers in PowerPoint (needs an Excel file inside), hits and errors as lines, phases and marked times in the chart, log lines and tables as evidence.

**Acceptance criteria**
- [x] The chart of the made-up run shows in PowerPoint with the right times and both axes.
- [x] A run of 8 hours has at most 300 points, and its highest number of users is still there.
- [x] A finding with a screenshot shows it undistorted, and none is in the client's file.

**Tests.** The values in the chart against the result, the picture rule for both versions, and those of part 4. **Files.** `crates/report/src/{slides/,facts.rs}`, `crates/service/src/{reports,evidence}.rs`, `docs/{report,later}.md`. **Hours.** 1.35 code, 0.35 tests, 0.3 review and pull request.

## Decided for Ahmed
- Wrong users are **corrected**, not only reported.
- Bars on the board are cards, bars on the run page are incidents.
- **`docs/report.md` and `docs/decisions.md` change:** PowerPoint comes before the team's template, in a neutral style, and before the zip. It has no preview, fewer slides than the order given there, and a chart with two lines instead of four, with a gap instead of shading.

## Risks
- The limits of 90%, 50% and 5% were reasoned, never run. The first tests may move them.
- Threads that write no row for long are missed. A merged file can then stay unnoticed, and its users are wrong as today.
