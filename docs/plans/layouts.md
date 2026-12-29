# Layouts and movement

Status: approved. Parts 1, 3, 5, 7, 8, 9, 10 and 11 are done.

## Goal
Each page answers first what somebody came to find out, and the board moves the way the prototype promised. Each part is the smallest version that works, 2 hours at most from the first line of code to the merge. Ahmed chooses afterwards where to put more effort.

**Found on the way: most animations are not missing, they are switched off.** macOS on Ahmed's computer has "Reduce motion" on. Redthread obeys it, so every duration is 0.01 ms and the threads don't swing. With it off, a stack fans out on hover, and a card in the fan rises while its neighbours make room. [fan.png](layouts/fan.png) shows both, taken from the app of today, except for the opened stack in its second picture. So part 1 is a switch in the app, and part 5 adds what is really missing.

## What each page is for
Pictures: `layouts/<name>.png` is the proposal, `layouts/<name>-today-and-proposed.png` has today on the left. All data is made up.

| Page | Somebody comes to | What is wrong today | Part |
|---|---|---|---|
| Fan of files | look through the evidence | The stack doesn't react for 200 ms. A picked card vanishes with the others. | 1, [picture](layouts/fan.png) |
| Run page | see whether it passed, what broke, when | Files take the best third, the rest is a long narrow column. What went wrong isn't there, though the page has already loaded it. | 2 and 6, [picture](layouts/run-today-and-proposed.png) |
| Board, far | see all problems at once | Each problem is as wide as four cards, also with one card in it. Always three columns: forty problems use a quarter of the screen. | 3, [14 problems](layouts/board-today-and-proposed.png), [40 problems](layouts/board-forty-today-and-proposed.png) |
| Board, near | work on it | A long text from an AI makes a card a wall of 15 lines. New cards are simply there, and cards jump when the board arranges itself. | 3 and 5 |
| Campaign | see which run broke what, and whether the fix helped | A list of names and "2 files read" | 7, [picture](layouts/campaign-today-and-proposed.png) |
| Opened card | read, judge, go on | It repeats the long text, has its buttons in two rows, and stands alone in an empty board with its neighbours cut off. A symptom is one table under the other. | 8, [cause](layouts/cause-today-and-proposed.png), [symptom](layouts/opened-card-today-and-proposed.png) |
| Report | read the verdict | The runs are sentences, not a picture. The right column is mostly empty. | 9, [picture](layouts/report-today-and-proposed.png) |
| Projects, project | go on with a campaign | Two pages of nearly empty lists, "Rename" on every row, no way to the board. Three kinds of header. | 4 and 10, [picture](layouts/projects-today-and-proposed.png) |
| New run, sessions | drop files; change the theme | Asks for things too early, opens scrolled down | 11, [new run](layouts/new-run-today-and-proposed.png), [you](layouts/you-today-and-proposed.png) |
| Login, script, limits form, AI tray, review bar, Reconcile, loose files, dialogs, loading and errors | | Fine for now | none |

## Order and hours
| Part | | Hours | Lane |
|---|---|---:|---|
| 1 | The switch for movement, and the fan | 2 | board |
| 2 | The run page says what went wrong | 1.5 | pages |
| 3 | The board fills the screen, and cards are short | 2 | board |
| 4 | One bar on every page | 1.5 | pages |
| 5 | Cards land and glide | 2 | board |
| 6 | The chart and the tabs of the run page | 2 | pages |
| 7 | The campaign page compares its runs | 2 | pages |
| 8 | The opened card | 2 | board |
| 9 | The report starts with the verdict of each run | 1.5 | board |
| 10 | Projects with their campaigns | 1.5 | pages |
| 11 | New run and "You" | 1 | pages |

19 hours, or about 9.5 with two sessions side by side: one takes the lane "board" (1, 3, 5, 8, 9), the other "pages" (2, 4, 6, 7, 10, 11). A part starts when no open branch holds its files: Detective, metrics, screenshots and Reconcile hold most of them now, but not `arrange.ts`. None needs Rust, a migration or a new library.

Files that both lanes touch: `en.json` (a block for each part) and `docs/frontend.md`; `ReportPage.tsx` in 1, 4 and 9; `ThemeBox.tsx` in 1 and 11; `BoardPage.tsx` in 4. So 1 is merged before 4, and 4 and 7 before 9.

## For every part
- **Checks:** `just check`, and the browser tests of the pages it touches. Contrast, keys and reduced motion pass in every theme that is built.
- **Text** goes into `en.json`, sizes and durations into the token files. No new token is needed, except those that parts 1 and 8 name.
- **Existing tests** keep what they prove. Where a page is rearranged, a test may look in another place, but never expects less.
- **Evidence** in the pull request: one picture of the page next to the one here.

## Part 1: the switch for movement, and the fan
**Goal.** Whoever wants movement gets it, whatever the computer says. The stack reacts at once. **Out of scope.** A new fan, dragging out of it, sound, a setting on the server.

**Scope**
- "Movement" with three choices: "As my computer says" (default), "Always", "Never". It stands beside the theme and in the list of keys, and is kept in this browser, like low effects.
- If the computer asks for less movement and nobody chose yet, the board says once: "Your computer asks for less movement, so everything stands still." with "Turn it on".
- `<html data-motion="full | none">`, set before the first paint. The three `prefers-reduced-motion` rules in the style sheets, `motion-reduce:`, `useCamera` and `effects.ts` go by it. "Always" lets threads hang too. Low effects stays a switch of its own and still wins for threads.
- Hovering a stack pushes its lower sheets out and tilts them at once (`speed-fast`), before the fan opens at 200 ms. In Clean they only slide. So does focus with the keyboard.
- In the fan, the lift uses `ease-spring`, as in the prototype. The picked card comes forward while the others fold back (`speed-base`), and the panel opens at the same time.
- Two new tokens for how far and how much the sheets of a stack move: `stack-peek` and `stack-tilt`.

**Acceptance criteria**
- [ ] With reduced motion in the system and "Always", the fan takes `speed-fan` to open. With "As my computer says" it is simply there.
- [ ] With "Never", nothing moves on a computer that allows movement.
- [ ] The hint shows once, and never again after a choice or after it was closed.
- [ ] Hovering a stack changes its look before the fan opens, and leaving it takes that back.
- [ ] A click on a card in the fan opens the panel at that file without waiting for the animation.

**Tests.** A browser test with emulated reduced motion for the three choices, one for the stack. The tests that emulate reduced motion today stay as they are. **Files.** `state/effects.ts`, `start.ts`, `theme/{theme,base,board,panel}.css`, `board/{Fan,KeysDialog,useCamera,BoardScreen}.tsx/.ts`, `ui/ThemeBox.tsx`, `report/ReportPage.tsx` (one class), `design/STYLE.md`, `docs/frontend.md`.

## Part 2: the run page says what went wrong
**Goal.** Within ten seconds: did it pass, what broke, when. **Out of scope.** The chart and the tabs (part 6), opening an incident here, new detection. "Worth a look" from the analysis ideas gets its place under this list.

**Scope**
- On top one sentence, always one of these: "Checkout and Payment break their limits from 14:31, at 1,200 users." (a broken action that has an incident), "Checkout is over its limit when the whole run is counted." (broken, but no incident), "All limits kept, 1 thing to look at." (an incident, nothing broken), "All limits kept.", or what is still missing. Beside it four numbers: actions over a limit, failed, users, requests.
- "What went wrong", directly under it: number, name, worst value, limit, when, error codes, what failed after it. Ten, then "Show all".
- The branch `preview` already has such a list, `ui/Incidents.tsx`. Take it over, restyle it, and keep its names. The names of cards are made on the server and may differ a little.

**Data.** `judged.detected.incidents` and the verdicts are in the answer of `/api/runs/{id}/analysis` already.

**Acceptance criteria**
- [x] At 1440 × 900, the sentence and the first three incidents are visible without scrolling.
- [x] The list has as many incidents as the analysis found, each with number, time and worst value.
- [x] A run without limits, without a script, or still being analyzed says so in the sentence, and nothing looks like a pass.

**Tests.** Unit tests for each sentence and for the rows. A browser test with the made-up run. **Files.** `ui/{RunPage,RunResults,ReadyRun}.tsx`, new `ui/{Incidents,runSays}.tsx/.ts`, `gallery/results.tsx`.

## Part 3: the board fills the screen, and cards are short
**Goal.** Zoomed out, you still see what the problems are. Zoomed in, a card is read in two seconds. **Out of scope.** Sorting by importance, folding problems, merging them, new zoom levels.

**Scope**
- A problem is as wide as the card columns it uses, one at least, instead of always four.
- The board is as many card columns wide as fits a wide screen best. Problems go to the highest free place, in their order. This was tried for the pictures with about 40 lines in `arrange.ts`: 14 problems with one card each go from 29% to 44%, so their numbers can be read. Forty problems go from 8% to 14%.
- The shape is a fixed 16 to 9, not the window. So the board is the same for everyone, and doesn't jump when the panel opens.
- What a person placed never moves. The rest may move when a card is added, as today, and part 5 lets it glide.
- **A card shows two lines of its text**, then "…", and three of its name at most. The full text is only in the opened card. This is for every kind of card and also for what an AI wrote.
- In a problem of one card column, the name of the problem takes two lines.

**Acceptance criteria**
- [ ] The board with forty incidents is shown at 12% or more at 1440 × 900.
- [ ] Fourteen problems with one card each are shown above 34%, so that cards have words and numbers.
- [ ] No two problems overlap, and no placed card or problem moves.
- [ ] A card with 600 characters is as high as one with two lines, and the text is complete in the opened card.
- [ ] Names and cards don't overlap at any zoom.

**Tests.** `arrange.test.ts`: widths, no overlap, placed ones stay, the same input gives the same board. The browser test for overlapping text runs as before. The one that expects three columns is written again, because the rule changes. **Files.** `board/{arrange,layout}.ts`, `board/arrange.test.ts`, `theme/{sizes.ts,board.css}`, `design/HANDOFF.md` and `docs/frontend.md` (one line each).

## Part 4: one bar on every page
**Goal.** From anywhere to anywhere in one click. **Out of scope.** What the pages hold, a side bar.

**Scope.** The bar of the board on every page: Redthread, the way here (Webshop / Checkout Q3 / Stress), and inside a campaign "Runs", "Board" and "Report". On the right the main button of the page, and "You", which is the page "Sessions" with a new name. The board keeps its own tools and gets only the three links, in the place of "Runs and files". The links to the demo boards and "About" move under "You".

**Acceptance criteria**
- [x] Runs, board and report of a campaign reach each other with one click, and the bar says where you are.
- [x] The bar doesn't move when changing between them, and fits at 1024 wide with long names.
- [x] A viewer sees no link to the report, and no button they can't use.

**Tests.** A browser test that walks runs, board and report, also by keyboard. **Files.** `ui/{TopBar,MorePages}.tsx`, new `ui/PageBar.tsx`, `routes/__root.tsx`, one line in `ui/{RunPage,CampaignPage,ScriptPage,SessionsPage,ProjectsPage,ProjectPage}.tsx`, `board/BoardPage.tsx` and `report/ReportPage.tsx`.

## Part 5: cards land and glide
**Goal.** You see what changed and where it went. **Out of scope.** A removed card that shrinks, the tilt while dragging, movement of cards that are off the screen, a new library.

| Moment | Prototype | Today | Then |
|---|---|---|---|
| A card is added, accepted or dropped | lands: from 1.12 and 1° | is simply there | lands, `speed-slow`, `ease-spring` |
| The board arranges itself, tidy up, undo | glides | jumps | glides, `speed-slow` |
| A card is confirmed | none | the seal is there | the seal lands, then the thread draws itself as today |
| The panel closes | none | is gone | slides out, `speed-base`. If that takes more than 20 minutes, leave it. |

**Acceptance criteria**
- [ ] Each row can be seen on `/demo/checkout`, and none on a board that just opened.
- [ ] "Put it on the board" with 30 incidents lands them together, not one after the other.
- [ ] A click, a key or a drag during a movement works at once.
- [ ] Threads end at their cards again when the glide ends. In between they may lag behind.
- [ ] With "Never", everything is simply there. An idle board draws no frames.

**Tests.** A browser test for landing, for closing the panel, and that nothing lands on opening. The test for an idle board stays. **Files.** `board/{BoardScreen,nodes,Card,Seal,CardPanel,useWires}.tsx/.ts`, `ui/SidePanel.tsx`, `theme/{board,panel}.css`.

## Part 6: the chart and the tabs of the run page
**Goal.** See when each thing went wrong, over the whole test. **Out of scope.** Charts for single actions, choosing the lines.

**Scope**
- Two tabs, "What happened" and "Files and settings". The second has the files, the script, the limits, name and type, and what was guessed. It opens by itself while a file needs a decision or nothing was analyzed yet, and says how many things wait.
- The chart over the full width: phases, users, the p90 of the main action with its name, and its p90 limit as a line if it has one. The failures of all actions at the bottom.
- Under it, on the same time axis, one bar for each incident with its number. At most six, then "and 9 more". Hovering or focusing an incident in the list shades its time in the chart.
- "Against the limits" stands beside the list, worst first, with the limit as a mark. Metrics and the table of phases come below.

**Data.** Users and p90 from `main.points`, as today. Failures from `scenarios[0].points`, joined by time. Those hold only an average, which never stands against a p90 limit. Older results have no scenarios, so they show no failures.

**Acceptance criteria**
- [x] At 1440 × 900, the sentence, the chart and the first three incidents are visible without scrolling.
- [x] Focusing an incident by keyboard marks the same time in the chart as hovering it.
- [x] Moving the edges of the phases works as before, also by keyboard.
- [x] An older result without scenarios still shows its chart.

**Tests.** Unit tests for the bars. The browser tests of the run page go to the right tab first, and prove the same. **Files.** `ui/{RunPage,RunResults,RunChart,PhasesBox,SlaBars,Incidents}.tsx`, `gallery/results.tsx`.

## Part 7: the campaign page compares its runs
**Goal.** Which run broke what, and did the fix help. **Out of scope.** "Better" or "worse" between runs, because the load differs and the run page compares with the baseline properly. Charts over all runs, choosing the measure, single requests.

**Scope**
- One table: a column for each run, a row for each user action with its p90. Over the limit is filled, bold and has the warning icon.
- The head of a column has a small chart (users, and the p90 of the main action), the name as a link, the users at most, and "2 of 7 over a limit" or "All limits kept". The last row is the share of failed requests.
- The newest six runs that have results are columns. All others are in a short list below, as today, with the state of their files.
- The limits are one line at the top, with "Change". Without any run, the page is the place to drop files: it makes the run and opens it.

**Data.** The page asks for the analysis of each shown run, the same answer that the run page keeps. Rows are matched by the names of the action. An action that a run doesn't have shows a dash.

**Acceptance criteria**
- [ ] Five runs and seven actions fit at 1440 × 900 without scrolling.
- [ ] Each number is the same as on the page of its run.
- [ ] A run that is still analyzed, has no results or no limits says so in its column, and shows no "kept".
- [ ] Files dropped on an empty campaign make one run and open it.
- [ ] A screen reader hears run and action for each number.

**Tests.** Unit tests for matching and for missing actions. A browser test with made-up answers. **Files.** `ui/CampaignPage.tsx`, new `ui/{RunsTable,SmallChart,runsTable}.tsx/.ts`, `ui/CampaignSla.tsx`, `gallery/run.tsx`.

## Part 8: the opened card
**Goal.** Read it and judge it without scrolling, and see on the board what it is tied to. **Out of scope.** Asking the AI to write shorter (the skills can do that later), a button "Add a hypothesis", a strip of the whole run.

**Scope, every kind of card**
- The text shows three lines, then "Show all". Clicking into it to write opens it fully. What stands in the text isn't repeated below it.
- One row of buttons under the text: first the decision ("Confirm", "Accept", or a quiet "Reopen" once decided), then "Recheck" and "Ask". Then the tabs.
- **The camera frames the card with the cards it is tied to** in the room beside the panel, instead of the card alone in the middle. It goes down to 60% at most (`ZOOM_TO_READ_LEAST`, new in `sizes.ts`). If they don't all fit, the card and its nearest ones.

**Scope, symptoms**
- The number large, beside it what is allowed. "When" is one line: "14:34 to 14:49, in step 2".
- "How it failed": the codes as bars with their count. "In each run" gets a mark at the limit. Requests and what failed after it show three rows, then "Show all".

**Acceptance criteria**
- [ ] A root cause with 600 characters and three files shows its buttons and its first file at 1440 × 900.
- [ ] After opening a card with two neighbours, all three are fully visible beside the panel.
- [ ] A symptom with two codes and five runs shows all of it without scrolling.
- [ ] Every button, name and number of today can still be reached, also by keyboard.

**Tests.** A unit test for what the camera frames. A browser test for a long text. The unit tests of a symptom. **Files.** `board/{CardPanel,PanelAsks,PanelEvidence,detail,useCamera,BoardScreen}.tsx/.ts`, `ui/Bars.tsx`, `theme/sizes.ts`, `gallery/symptom.tsx`.

## Part 9: the report starts with the verdict of each run
**Scope.** The first sentence is the headline, the title of the campaign stands small above it. Under it a strip: for each run a small chart (users and average response time), its users, and "2 over a limit" or "None over a limit". The three numbers and the pins stay. "Tied to the board" is only there after pressing a pin, and otherwise two lines under the outline. After "Write it", the parts appear one after the other once, as in the prototype, and any key skips it. **Out of scope.** The file, the export, the wording, the data. `ReportedRun` has the users, the points and how many are over.

**Acceptance criteria**
- [ ] The strip shows every run of the report.
- [ ] A run without limits says "No limits". "All limits kept" is never said, because the data can't tell it from "too little data".
- [ ] Pressing a pin still opens the evidence beside the text, and the limits without a cause can still be reached.
- [ ] Opening a finished report moves nothing.

**Tests.** The browser test of the report page, with a run without limits. **Files.** `report/{OpenReport,ReportPage,Outline,Beside}.tsx`, new `report/RunStrip.tsx`, `ui/SmallChart.tsx`, `theme/report.css`.

## Part 10: projects with their campaigns
**Scope.** Projects are boxes, two beside each other, with their campaigns as links and "New campaign". "New project" is a button with a dialog. The page of a project stays, for renaming and deleting, behind its name. **Out of scope.** Search, favourites, dates of runs (the picture has them, but the server doesn't say them).

**Acceptance criteria**
- [ ] A campaign opens with one click from the start page.
- [ ] A new project or campaign can be made by keyboard, and the focus comes back.
- [ ] A person without any project sees what to do first.

**Tests.** The browser tests of projects and banishing, adapted to the dialog. **Files.** `ui/{ProjectsPage,ProjectPage,NamedRow}.tsx`.

## Part 11: new run and "You"
**Scope.** A new run opens at the top; today it is scrolled down by 200 px. While it is empty, the place to drop files comes first, with what each file is for. The limits and the name stay below it, because they can be set while large files are uploaded. "You" has two columns: look and movement on the left, logins, AI agents and password on the right. **Out of scope.** The upload, a page that keeps its shape while files are read, the login page.

**Acceptance criteria**
- [x] A new run opens with its title visible.
- [x] A file that needs a decision says so on top, with its buttons.
- [x] "You" fits at 1440 × 900 with two sessions and one token.

**Tests.** The browser tests of a new run and of the sessions. **Files.** `ui/{RunPage,RunFiles,SessionsPage,ThemeBox}.tsx`.

## What changes in the rules
- `design/STYLE.md` and `docs/frontend.md`, "With reduced motion, everything is simply there": add "unless the person chose otherwise". `docs/frontend.md`, low effects: the system's wish counts only without such a choice. (1)
- `design/HANDOFF.md`, "Problems lie in three columns": as many as fill a 16 to 9 board. `docs/frontend.md`: two lines of text on a card. (3)
- `docs/decisions.md`: no line is overturned. Two are added: movement belongs to the browser, like low effects, and the shape of the board is the same for everyone.

## Decided for Ahmed
- Movement follows the computer until somebody chooses. The board offers it once, because Ahmed asked for movement and the Mac turns it off.
- The run page gets tabs, because the files matter once and the result matters each time.
- The table of runs shows numbers and never says which run is better, because the load differs.
- Reviewed by one adversary and one defender. After it, the run page became two parts, the bar moved up, and three pictures were corrected.

## Rejected
- **For now:** a removed card that shrinks (removed cards must be kept alive for it), the tilt while dragging, a picked file that grows into the panel, "Add a hypothesis" in a symptom, "Show older" runs.
- **A side bar:** takes width from the board. **Pages that fade into each other:** waiting without a reason. **Numbers that count up:** they show wrong values.
- **A thread that draws itself on the login page:** a thread means a confirmed cause.
- **A board as wide as the window:** two people would see two boards.

## Risks
- **Part 7 loads up to six analyses.** If that is slow with real files, it shows three runs, and a short answer for lists goes into `docs/later.md`.
- **Part 5, threads during a glide.** If they look torn, they fade out for the glide and come back.
- **Part 3 rearranges boards that people know**, once. What they placed stays.
- The pictures are drawings in the app's own styles, except the board, which is the real app with a trial of part 3.
