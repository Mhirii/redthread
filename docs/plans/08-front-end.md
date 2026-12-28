# 8. Full front end on the fake backend

Status: approved

**Time limit: Friday 8 January 2027.** What isn't merged that evening is cut or moved, in the order under [If time runs out](#if-time-runs-out).

## Goal

Every screen drawn in `design/` works in the browser with made-up data, looks like the drawing, and can be used by keyboard alone. Making a feature real later means replacing the fake backend behind it, not the screen.

## Decisions

Ahmed settled the first. The managing session took the others on the night of 27 to 28 December 2026, under Ahmed's words from that night, and Ahmed reviews them afterwards.

| # | Question | Recommendation |
|---|---|---|
| 1 | Which themes? | **Settled by Ahmed: Casebook only.** "for themes you can start with casebook and defer "detective" and "clean" to later when we have implemented most of the project." |
| 2 | That plan gives the new look of login and sessions to task 6. My task gives it to pull request 1 here. | **Here.** It needs nothing from other tasks, and task 6 then starts on finished components. Its decision 1 has to change to match. |
| 3 | React, Router and Query take 103 of the 150 kB, before our own pages and typefaces. | **Settled by Ahmed: size never limits a feature.** "I will not sacrifice functionality and features for page load sizes, if we exceed 150kb then it's okay, we can also show a detective/perf-engineer themed loading screen until everything comes in. Even if we reach megabytes". See [Size](#size). |
| 4 | Threads need WASM, which our content security policy blocks. | **Add `'wasm-unsafe-eval'` to `script-src`.** It allows WASM and nothing else; `eval` stays blocked. |
| 5 | A pasted screenshot can't be shown before it is uploaded, also because of the policy. | **Add `blob:` to `img-src`.** Not needed in the end: a canvas shows it without that. |
| 6 | Two new development tools: `@axe-core/playwright` for the accessibility check (MPL-2.0, already allowed for tools), and `wasm-bindgen` for `physics` (MIT or Apache-2.0). | **Both.** Neither `docs/` nor `design/` names them. |
| 7 | The design has a phone layout, the docs say desktop only. | **Desktop only**, as `design-docs` proposes. |
| 8 | The design offers Undo after showing something to the client. `domain.md` forbids it. | **Keep `domain.md`:** a dialog first, no Undo. |
| 9 | An item can only go to the client once a person checked it, but no drawing has a button for that. | **Add "I checked it"** to the notice that already explains why the item can't be shown. |
| 10 | Low effects needs a manual switch "in settings", and Settings isn't drawn. | **Put the Toggle in the Keys dialog of the board.** It is remembered in this browser, since it depends on the machine and not on the person. |
| 11 | "On the same clock": three measurements of an opened card on one time axis. Only the prototype has it, no list names it. | **Build it** in pull request 5. It shows what came first, which is what a cause depends on. |
| 12 | "Shorter and simpler", a button on each report paragraph. Also only in the prototype. | **Later, with the built-in AI (21).** An AI has to write the shorter text. |
| 13 | `domain.md` wants buttons for undo and redo. The design has keys and the toast. | **Build them**, as two IconButtons in the corner tools, in pull request 5. Without them, someone using only the mouse can't undo once the toast is gone. |
| 14 | May a ruled out card get new links? The prototype refuses, task 7's draft allows both. | **Refuse on screen** and say why. Reopen the card first. |

**The reality check.** Ahmed lifted the rule that the front end waits for it: "you can start the frontend with or without that check, I will review tomorrow anyway". The check itself stays in task 5. The lines that change are `decisions.md` 14 and `tasks.md` 5, 20, 45, 62, 70, 71 and 76. `design-docs` changes them (its rows N2, N4 and N5), so this task doesn't.

One correction to its N4: only pull requests 3 to 10 need task 7, and none needs task 6.

## In scope

Ten pull requests. Each leaves a working app and can be reviewed alone. They are built one after the other. The "Behaviour" part of `HANDOFF.md` is the detail behind each section below: the review of a pull request ticks off every line of it that belongs there.

| # | Pull request | Needs | Touches besides `web/` |
|---|---|---|---|
| 1 | Casebook, base components, login and sessions | - | `scripts/`, `docs/` |
| 2 | The operator's text file, and the About page | 1 | `crates/api`, `bins/redthread`, `tests/`, `docs/` |
| 3 | Fake backend and the board to look at | 1, task 7 | `crates/testgen`, `crates/core` (test cases only) |
| 4 | Red threads | 3 | `crates/physics`, `crates/api` (policy), `scripts/` |
| 5 | Opened card, evidence, the fan and undo | 3 | - |
| 6 | Moving, connecting and adding | 5 | `crates/api` (policy) |
| 7 | Suggestions, questions and Reconcile | 6 | - |
| 8 | New run | 6 | - |
| 9 | Report, internal version | 5, 8 | - |
| 10 | Client version and export preview | 9 | - |

### How it is built

**Where the arranging runs: in the browser.** Only the browser knows how tall a card is.

- It is one plain function: card heights and placed positions in, all positions out. It touches neither React nor the page, so it is tested alone.
- Heights are measured once in a hidden layer, 280 wide, after the typefaces have loaded, and again when a card's text changes. React Flow gets them ready-made. It can't measure cards off screen, because it doesn't draw them.
- Arranging writes nothing. Only a move by a person becomes an op.
- If two placed cards overlap on this screen, because fonts or text changed, one is shown a little aside. Nothing is saved.

**The fake backend** is `web/src/api/fake/`, loaded only on the demo pages. The demo sits behind login and is marked "Demo". It has the same functions as the real client, uses task 7's types and ops, and lives in memory: a reload starts over. Tasks 6 and 9 to 12 replace it piece by piece, and the last one deletes it.

- Applying an op and checking a link happen in TypeScript, because the real app needs them too, to show a change before the server answers. Rust stays the authority: `core` writes test cases, and the TypeScript must give the same answers.
- Pretend work such as "reading the file" takes a fixed time and never calls an AI.

**The data** comes from two places:

- `testgen` writes a board with 200 cards, 50 threads, forty incidents and long names. Charts and tables are computed from the same samples.
- The invented "Checkout Q3" board from the prototype, to compare each screen with its screenshot. Its AI gets a neutral name.

**Keyboard.** React Flow makes every card a Tab stop and has arrow keys of its own. Both are switched off. The board is one Tab stop with our keys from `KEYBOARD.md`.

### 1. Casebook, base components, login and sessions

- `theme.css` and Casebook's two typefaces (four files) with their licences, in `web/src/theme/`. Only Casebook's values move, without the parts of `theme.css` that name Clean or Detective. `data-theme="casebook"` stands in `index.html`, so nothing flashes and no script is needed.
- The old light and dark colours go.
- Button, IconButton, TextField, Password, Notice, Toast, Tooltip, Progress, List, Dialog, Icon
- Login and sessions rebuilt from them, as "Not designed yet" in `HANDOFF.md` says: one box on the login page, sessions as a List, a Dialog before revoking
- Components read tokens and never ask which theme is on. Nothing else is built ahead for the other themes.
- The loading screen: a stopwatch around an eye, with a line that says what is being fetched. `design/` has no drawing of it, so [this is how it looks](08-loading-screen.png).
- Checks: contrast, accessibility and the lint rule. Sizes are printed.

Done when:

- [x] Login, logging out, changing the password, and revoking one or all other sessions work as before, by keyboard alone.
- [x] Revoking a session asks first. Esc cancels, and focus returns to the button.
- [x] Every colour pair in `contrast.json` for Casebook meets its value, computed from the real token file.
- [x] The accessibility check finds nothing on any state of both pages.
- [x] A hex colour, an arbitrary size or a Tailwind default colour in a component fails `just check`.
- [x] The loading screen shows only when loading takes a noticeable moment, goes as soon as the page is ready, and offers a retry when loading fails.

**Existing tests that change because the behaviour does:** `sessions.spec.mjs` and `pages.test.tsx`, since revoking now asks first and sessions are no longer a table. The browser tests run in Casebook instead of light and dark.

### 2. The operator's text file, and the About page

- The text moves to a data file that both the page and the server read. An operator's file holds only the lines they replace.
- At start the server checks that each line exists, keeps its placeholders, and isn't empty where that is forbidden. Bad lines are logged by name, never by content, and the original is used.
- The replaced lines travel inside `index.html` as data, not as a script. So there is no new public route.
- The About page shows the version and the licences of the typefaces. The full list of third-party licences comes with the container image in task 6. `design/` has no drawing of this page, so it uses plain components. Login and sessions link to it.
- A request that gets no answer within 30 seconds counts as "can't be reached". Decided after pull request 1, where a login could wait forever.

Done when:

- [x] A replaced line shows on the login page without a rebuild, in all three browsers.
- [x] A line with a missing placeholder, an unknown name or a forbidden empty value falls back to the original and is reported.
- [x] Text containing HTML is shown as text.

### 3. Fake backend and the board to look at

- `testgen`'s board, the fake backend, the rules shared with `core`
- TopBar, Menu, Problem, Card, CardState, CardZoom, Stack (closed), Tag, Author, KeyHint, Legend, Search, Choice, the map and the corner tools
- Arranging, the three zoom levels, picking a run, "for you", the Keys list
- Moving around by keyboard

Done when:

- [x] The "Checkout Q3" board matches `casebook-board.png`, compared by eye, without what comes later: the threads, and each button that opens something not built yet. Such a button appears in the pull request that builds its target.
- [x] On the forty-incident board, no text or card overlaps at 100, 62, 48, 34, 20 and 10%.
- [x] With any mix of placed cards, arranging never changes a placed position.
- [x] Every card can be reached with the arrow keys, and Page Up and Down visit every problem.
- [x] Searching or picking a run fades cards and never removes one.
- [x] TypeScript and Rust agree on every generated case for ops and links.
- [x] The board's libraries load only on the board, behind the loading screen.

### 4. Red threads

- `rope.rs` and `world.rs` in `physics`, drawn by PixiJS on one canvas over the cards
- The thread hangs, sways and settles, and draws itself when a chain is confirmed. Any key or click skips that.
- Links of the selected card as quiet lines
- Low effects: plain SVG curves, no PixiJS, no WASM. On by hand, with reduced motion, without WebGL, or when frames are slow.

PixiJS and WASM load after the cards are visible.

Done when:

- [x] A thread appears only when every card on its way is confirmed.
- [x] An idle board asks for no frames for five seconds, with threads and in low effects.
- [x] With 200 cards and 50 threads, panning and zooming run at 60 fps on this machine, and at 30 fps or more in low effects with the CPU slowed four times. Measured by hand. Dragging a card is measured in 6, which brings it. The old laptop is checked before a release, as `quality.md` says.
- [x] Low effects loads neither PixiJS nor WASM, and every feature still works.

### 5. Opened card, evidence, the fan and undo

- SidePanel, Tabs, Message, Source, Bars, Table, EvidenceFile, and the open Stack. Consequences of a failure fan out the same way.
- The eight drawings, made from a short spec, and screenshots as they are
- Confirm, rule out with a reason, reopen, "I checked it"
- Who can see the card, with Select. Choosing Client opens the publish dialog of `domain.md`: what the client will see, and that it can't be taken back.
- Editing a card's title and text in place. A card the client already sees keeps its old text there until someone checks the new one.
- "On the same clock"
- The Discussion and History tabs
- Undo and redo, by key, from the toast and with two buttons in the corner tools, since this is the first pull request that changes a card

Done when:

- [x] The panel and the fan match their screenshots, and the board stays usable beside them.
- [x] A drawing shows only values read from its file. A spec that points at missing lines gives a sentence, not a drawing.
- [x] Every link of a card is also a row in the panel.
- [x] An unchecked card can't be set to Client, and the panel says why.
- [x] Undoing then redoing any series of changes gives the same board. Showing something to the client is skipped.
- [x] Setting a card to Client asks first and offers no Undo.
- [x] Opened with a key, the panel takes focus. Opened with the mouse, focus stays.

### 6. Moving, connecting and adding

- Dragging cards and whole problems, with the dashed landing place, alignment lines, and neighbours that make room
- Tidy up, moving to another problem, renaming and merging problems as far as task 7's ops allow
- Connecting by the dot or `C`, with the menu and the sentences that say why not
- Files dropped or pasted, loose files, the "Add it" form with what was guessed, "Check again", drawing on a file
- New cards, and notes that start private
- DropArea, Tray, and "Connect" in the opened card

Done when:

- [x] Move, connect, add and undo each work with the mouse and by keyboard alone.
- [x] Each of them is undone in one step.
- [x] A card a person placed moves only when a person moves it, or accepts it in "Tidy up".
- [x] A card dropped outside every problem goes back, and a toast says why.
- [x] `Enter` adds a file with nothing filled in, and what was guessed is marked until someone checks it.

### 7. Suggestions, questions and Reconcile

- Suggestion, AskToShow, BeforeAfter, the AI tray with its steps and Stop
- Reviewing with A, D and S while the board flies to each card. Answering a question.
- Reconcile with its seven kinds of proposal
- "Recheck" and "Ask" in the opened card, and "Ask the AI" in its discussion. The buttons arrive here, not in 5.
- The card being read, with its moving line
- What the tray says without an AI

Done when:

- [x] Accepting a suggestion puts it on the board as open, never as confirmed.
- [x] AskToShow with one of its four parts missing is refused.
- [x] Accept, deny, "accept the rest" and "undo everything" leave the board as expected, by keyboard alone.
- [x] An answer cites its files, or says what it would need. Without an AI the question waits in line.
- [x] Nothing blocks while a job runs, and Stop stops it.

### 8. New run

Task 6 built the empty and the reading page on the real upload ([plan 6](06-upload.md), section 7). Left for here, on the demo: the ready page, with its chart, numbers, timeline and phases.

- The page in its three states: empty, reading, ready
- RunChart, Stats, RunTimeline, Empty and LineWork
- Broken and unknown files, guessed phases that can be dragged, everything guessed with a way to change it

The first run of a campaign asks once for the SLAs, because `pipeline.md` requires them. Task 6 connects the page to the real upload. The results shown here are the ones in the drawing, not the parse results view with the script tree.

Done when:

- [x] Empty and ready match their screenshots, and reading matches the prototype, which has no screenshot of it.
- [x] A broken file says what is wrong and offers a way on.
- [x] Phases can be moved by keyboard, and the results follow.
- [x] The averages in the chart and the table match.

### 9. Report, internal version

- Outline, ReportParagraph, sources that open the evidence, editing in place, marked sentences, "Update"
- Results per run and per scenario: chart, what stands out, table
- "Limits without a cause", for the editor only

Done when:

- [x] The filled report matches its screenshots, and the empty one the prototype.
- [x] A marker placed in open, ruled out and question cards is found nowhere in it.
- [x] Every chart's averages match the table under it.
- [x] "Update" leaves edited paragraphs alone. Reopening a card marks every sentence that rests on it.

### 10. Client version and export preview

- Ticking findings and recommendations with Checkbox, dashed lines for what is hidden, separate edits
- The check for contradictions before sending
- The preview of slides and Markdown in a neutral team style, with Slide and its own typeface, loaded only there

Download is disabled and says why: Markdown files come with task 12, PowerPoint and PDF with task 20.

Done when:

- [x] Nothing shows in the client version until ticked, and only checked items can be ticked.
- [x] A marker in hidden, open, ruled out and question cards is found in neither the client version as the client gets it nor any preview. The editor's dashed lines are the only place that names a hidden item.
- [x] Ticking one item or "Show the 5 checked ones" uses the publish dialog from 5, once for all of them, without Undo.
- [x] Slides come in the order `HANDOFF.md` gives, for every run or only what matters.
- [x] A gap in a chart that nothing explains is reported before sending.

## Size

Measured on 2026-12-28 with the production build. All figures are compressed.

There is no limit ([decision 3](#decisions)). The build prints the sizes, and each pull request gives them, so that a jump is noticed. Each page loads its own code, and the board's libraries load only there.

| First load | kB |
|---|---|
| Today, sessions page | 134.5 |
| Of which React, Router and Query | 103 |
| After pull request 1, with the dialog and the toasts loaded up front | 169.5 |
| Of which before the loading screen can show | 9.2 |

| Typefaces of Casebook | kB |
|---|---|
| Geist 400, 500 and 600, Bodoni Moda, all on the login page | 52.2 |
| The slides' typeface, only in the export preview | 59.1 |

| Added by the board | kB |
|---|---|
| React Flow, the Base UI parts of the first view, Motion's small version, Zustand | about 134 |
| PixiJS, without the parts we don't use | about 110 |
| Our own code, CSS and the WASM file | not known yet, about 105 left |

After pull request 3 the first load is 175.6 kB, or 275.7 kB with the board.

The opened card, forms and Reconcile load when first used. Pull request 3 adds the board to the sizes the build prints.

## Out of scope

Nothing from `design/` or phase 2 is dropped without a line here.

| What | Where it goes | Why |
|---|---|---|
| Clean and Detective | Later, once most of the project works. `design-docs` proposes a row after task 12. | Decision 1. [What they need](#clean-and-detective-later) |
| Parse results view with the script tree, projects, campaigns, runs | 6 | Not drawn, and `HANDOFF.md` says to ask |
| Banish and obliterate dialogs | 9 | `design-docs` adds them there |
| Real storage, live updates, what a viewer sees | 9 | Needs the server |
| SLA settings page | 10 | Not drawn |
| MCP tokens on the sessions page | 11 | Already placed there |
| Real report and Markdown download | 12 | The preview comes first |
| Real log, metrics and screenshot reading | 14, 15, 16 | The fake shows made-up ones |
| Board-wide history mode, zip | 17 | Not drawn. The History tab of a card is in 5. |
| PowerPoint and PDF files, a team's own style | 20 | v1 |
| A real built-in AI, and "Shorter and simpler" | 21 | v1, decision 12 |
| Members page | 22 | Not drawn |
| Settings page | No task yet | Not drawn. Its first content is the theme picker. |
| Light themes | After v0 | Decided in `HANDOFF.md` |
| Phone layout, long press | After v0 | Decision 7 |
| Plain tone | Dropped | One wording for everyone |
| Prototype screens 1 to 3 | Dropped | Early drawings, replaced by 4 to 10 |

### Clean and Detective, later

- Their tokens and typefaces, with the size of each. Detective's typefaces are the heavy ones, about 135 to 160 kB more on the board.
- Their own rules for cards, evidence files and the thread. In Clean the thread is a plain curve.
- The picker, and the choice saved per user, set on `<html>` before the first paint
- Every check repeated in each: screenshots, contrast, accessibility, overlap and size

**So phase 2's "every screen" isn't fully met by this task.** It delivers every screen that is drawn. Projects, campaigns, the parse results view, settings, members and history mode need drawings first. Task 6 is the first to wait for them.

## Where everything from the design is

**Components, all 49**

| PR | Components |
|---|---|
| 1 | Button, IconButton, TextField, Password, Tooltip, Toast, Notice, Progress, Dialog, List, Icon |
| 3 | Choice, Search, TopBar, Menu, KeyHint, Tag, Legend, Author, Card, CardState, CardZoom, Problem, Stack (its fan in 5) |
| 4 | Thread, Toggle |
| 5 | Select, Tabs, SidePanel, Table, Bars, Message, Source, EvidenceFile |
| 6 | DropArea, Tray, Moving |
| 7 | BeforeAfter, Suggestion, AskToShow |
| 8 | Empty, Stats, RunTimeline, RunChart, LineWork |
| 9 | Outline, ReportParagraph |
| 10 | Checkbox, Slide |

**Agreed screens and their behaviour**

| Screen | PR |
|---|---|
| Full board | 3, threads in 4 |
| Opened card | 5 |
| AI at work | 7 |
| New run | 8, empty and reading in task 6 |
| Adding things | 6 |
| Reconcile | 7 |
| Report | 9, client version and export in 10 |

**Keys**

| Key | PR |
|---|---|
| Arrows, Page Up and Down, `/`, `+`, `-`, `0`, `?`, Esc | 3 |
| Enter, `F` and the arrows inside the fan, Ctrl or Cmd with Z, and with Shift and Z to redo | 5 |
| `C`, Alt with an arrow, `N` | 6 |
| `A`, `D`, `S` | 7 |
| Left and Right on a chart | 8 |

Redo is in `domain.md` but missing from `KEYBOARD.md`. The rules on focus and on what a screen reader hears apply from the first pull request that has the part.

**Tests asked for by `HANDOFF.md`**

| Test | PR |
|---|---|
| Contrast pairs | 1 |
| Accessibility on every screen | 1, then each one |
| Lint rule | 1 |
| Text and cards never overlap | 3 |
| Arranging leaves placed cards alone | 3, again in 6 |
| Board without a mouse | Moving around in 3, open, fan and undo in 5, the rest in 6 |
| Averages match the table | 8, 9, 10 |
| Marker in unproven cards | 9, 10, and on the real report in 12 |

**Phase 2 and what other tasks moved here**

| Line | Where |
|---|---|
| Every screen and animation | All, except what isn't drawn |
| Low-effects mode | 4 |
| Real schema and ops, forty incidents, long names | 3 |
| Final look of login and sessions, contrast check | 1 |
| Operator's text file, About page | 2 |
| Theme switch, Plain tone | [Out of scope](#out-of-scope) |
| WASM build, 200-card and idle tests | 4 |
| Time limit | At the top |

## Tests

| Test | What it proves |
|---|---|
| Playwright on `web/gallery`, a page with each component in each state | Every state, its keys and its focus. Vitest has no browser here, so it can't check focus. The page is built for the tests alone and never reaches the product. |
| Contrast, from `contrast.json` and the token file | Text can be read |
| `axe` in Playwright, each screen and state | No accessibility findings. Cards faded on purpose are left out. |
| Playwright with reduced motion, from 1 on | Nothing moves: no fan spring, no cards sliding, no board flying to a card |
| Random boards through the arranging function | No overlap, placed cards never move |
| Boxes on the forty-incident board, read in a real browser at six zoom levels | The same with real text and fonts |
| Cases written by `core`, run in TypeScript | Both sides apply ops and refuse links alike |
| Random changes, undone then redone | Nothing is lost |
| Playwright without a mouse | The board can be used by keyboard alone |
| Count of requested frames on an idle board | It really sleeps |
| Chart averages against the table | The report doesn't contradict itself |
| Marker search in every version and preview | Nothing unproven gets out |
| Text file: good, bad and hostile lines | An operator can't break the app |
| Policy test in `crates/api` | Only the two approved additions were made |

## Checks

- `just check` before each push, `just merge-check` on the final commit of each pull request.
- Playwright runs Casebook in Chromium, Firefox and WebKit: three runs instead of six.
- I compare every screen with its drawing in the browser. There is no automatic picture comparison, since fonts differ per machine.
- Before each pull request, six to eight Haiku agents compare it with `design/` and look for missing states, keyboard dead ends, text outside the text file and values outside the tokens. One or two Sonnet agents prove each finding right or wrong. They only read.
- An Opus agent (high) then uses the real pages, by mouse and by keyboard alone, and compares them with their drawings.
- Last, a fresh Opus agent (extra high) reviews the diff against this plan and `design/`. A small pull request needs fewer agents.
- No expected result or lint setting is loosened. The size check no longer fails, because Ahmed dropped the limits. The lint rule is new.

## Libraries

Already chosen in `docs/`, added when first used: Base UI (1), React Flow, Zustand and Motion (3), PixiJS (4). uPlot isn't needed: `RunChart` is SVG, which `COMPONENTS.md` allows too. react-markdown isn't needed either: the Markdown is shown as the file will be. TanStack Virtual isn't needed by any drawn screen; it waits for the script tree in task 6.

All are MIT, checked on npm. Current docs are read again before each one is used.

## Docs to fix

`design-docs` brings the rules in line with the design. This task only records what it settles, in the pull request that settles it:

| File | Change | PR |
|---|---|---|
| `frontend.md`, `quality.md`, `decisions.md` | No size limits, and the loading screen | 1 |
| `architecture.md` | How the operator's text file works, and its place in the configuration | 2 |
| `frontend.md` | Where arranging runs | 3 |
| `architecture.md`, `development.md` | WASM in the build and in the setup, the two policy additions | 4, 6 |
| `decisions.md` | One line for each approved decision above | The one that uses it |

## Steps

1. Approval of this plan. Rename the branch to `front-end`.
2. Pull requests 1 and 2. They can start at once.
3. When task 7 is merged: 3, then 4 to 10 in order.
4. In each: tests with the code, compare with the drawing, the agents' check, review by a fresh session, `just merge-check`, open the pull request, stop.

If task 7 is late, pull request 3's arranging function can be built first, because it needs only sizes and positions.

## If time runs out

Cut in this order, the first two as `product.md` says:

1. Sway. Threads still hang and draw themselves.
2. The Discussion tab.
3. Slide preview. Task 20 needs it, v0 doesn't.
4. Drawing on a file by hand.
5. New run moves to task 6, which needs the page anyway. Its chart is then built in 9, because the report needs it.

Never cut: keyboard, accessibility, undo, the marker tests, and the rule on placed cards.

## Risks and assumptions

- **Task 7 decides the types.** If they differ from "Data model" in `HANDOFF.md`, pull requests 3 to 10 follow the types, and I list what changed.
- **Time left out of the numbers has no place in task 7's draft.** 8 and 9 draw it. Task 7 is asked to add it, and these follow its types.
- **`design-docs` isn't approved yet.** Decisions 7 and 8 lean on it. Rows here follow what is approved there.
- **The limit is tight.** It assumes task 7 is merged by 30 December and pull requests are reviewed within a day. `just merge-check` takes about 30 minutes, ten times.
- **WASM size is unknown.** The first step of pull request 4 is a small rope, measured before anything is built on it.
- **PixiJS needs an extra import** under our policy, because it normally builds code at run time. Tested in all three browsers first.
- **"Files" everywhere**, although Casebook's prototype says "plates".
- **Failed runs get a square**, as `CONTRAST.md` says, although the screenshots show round dots.
- **Wrong fake.** Passing tests here don't prove the server hides anything. Tasks 9 and 12 repeat the visibility tests on the real one.

## Evidence

**1. Casebook, base components, login and sessions.** Checked on 2026-12-28 on macOS. Browser tests are in `web/e2e/` and run the real release binary in Chromium, Firefox and WebKit.

| Criterion | How it was shown |
|---|---|
| Everything works as before, by keyboard alone | "logging in works with the keyboard alone", "sessions are managed with the keyboard alone" and "everything is logged out with the keyboard alone" |
| Revoking asks first, Esc cancels, focus returns | "one session is revoked", "on a slow network the focus isn't lost after a revoke" and "the focus stays in the row when its session ends behind the dialog" |
| Colour pairs | `scripts/contrast.test.mjs`, 135 pairs, against `web/src/theme/theme.css` |
| Accessibility check | It runs on both pages in each state, on the error pages, on the loading screen, and on `web/gallery` with every component |
| Colours, sizes and times outside the theme | `scripts/tokens.test.mjs`, and `web/scripts/tokens.mjs` in the lint check |
| Loading screen | "the loading screen waits a moment before it shows", "the next page's loading screen gives way to it" and "an app that can't load says so, and loads on a second try" |

If the very first script doesn't arrive, the page stays empty: it is the one that would say so, and text may only stand in the text files. It weighs 9 kB, so this is accepted.

**2. The operator's text file, and the About page.** Checked on 2026-12-28 on macOS.

| Criterion | How it was shown |
|---|---|
| A replaced line shows without a rebuild | "an operator's lines show without a rebuild, as text and nothing else" in `text.spec.mjs`, with the release binary in three browsers, and `replaced_lines_are_in_every_page` |
| Bad lines fall back and are reported | `a_bad_line_falls_back_to_the_original` in `crates/api/src/text.rs`, and `a_replaced_line_that_is_wrong_is_logged_by_name_only` in `binary.rs` |
| HTML is shown as text | The same browser test, and `text_cannot_leave_its_attribute` |
| Version and licences | "the About page shows the version and the licences, by keyboard alone" |
| Time limit | "a login that never gets an answer says so, and can be tried again", and `client.test.ts` |

**3. Fake backend and the board.** Checked on 2026-12-28 on macOS. The board's browser tests are in `web/e2e/board.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| Matches `casebook-board.png` | Compared by eye, screenshots with the pull request |
| Nothing overlaps | "with forty problems, nothing overlaps at …" at 100, 62, 48, 34, 20, 10 and 5%, going through all forty problems in the first four |
| Placed cards stay | `arrange.test.ts`, with random mixes |
| Reached by keys | "arrow keys reach every card of …" and "page keys visit every problem" in `board.test.ts`, on both boards, and "the board works by keyboard alone" |
| Searching or picking a run only fades | "searching fades the other cards, and Enter goes to the first match" and "a run and what waits for me fade the rest, and stay after a reload" |
| TypeScript and Rust agree | `cases.test.ts`, on cases written by `crates/core/tests/board/cases.rs` |
| Libraries load only on the board | "the demo board opens from the sessions page", which looks into every script the browser got |

Also done: a toast no longer covers the field someone types in, and uploading a part of a file has its own time limit.

**4. Red threads.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/threads.spec.mjs`, and run in three browsers.

| Criterion | How it was shown |
|---|---|
| A thread only when all is confirmed | `threads.test.ts`: taking back the root cause or the hypothesis takes the red from the whole chain, and every card on every thread of both boards is confirmed |
| No frames when idle | "an idle board asks for no frames", for five seconds far out and up close, with threads and in low effects |
| Speed | Below, measured by hand in Chromium on the board with 200 cards and 50 threads |
| Low effects loads neither | "low effects loads neither PixiJS nor WASM, and is remembered". The tests of the board run in low effects, except for those of the canvas |

Frames per second, on an M1 Max:

| | Panning | Zooming |
|---|---|---|
| Threads that hang | 60 | 60 |
| Low effects, CPU slowed four times | 60 | 37 or more |

The first time that threads show, one frame can take long, while the graphics driver prepares itself. Dragging a card comes with pull request 6, and is measured there.

Two things differ from the list above. Quiet links, and a thread into another problem, are SVG under the cards, as in the drawings. And `wasm-bindgen` turned out not to be needed.

Nothing on the demo boards could be confirmed or moved then. Pull request 5 brings confirming, and 6 moving.

**5. Opened card, evidence, the fan and undo.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/card.spec.mjs`, and run in three browsers.

| Criterion | How it was shown |
|---|---|
| Matches `casebook-opened-card.png` and `casebook-fan.png` | Compared by eye, screenshots with the pull request. "opened with the mouse, the focus stays and the board can be used" |
| Only values from the file | "a drawing shows only values that are in its file" in `memory.test.ts`. The sentence for missing lines is on the page of components |
| Every link is a row | "every link of a card is a row in its panel", for every card of both boards |
| An unchecked card can't be shown, and showing asks first | "a card is only shown to the client once it is checked, after a question" |
| Undo and redo | "undoing and redoing any series of changes gives the same board", with sixty random changes, eight times, and again with some shown to the client in between |
| Where the focus goes | "a card opens, fans out, changes and is undone without a mouse" |

The panel has no Recheck, Ask or Connect yet. They come with pull requests 6 and 7. A suggestion opens to be read, and is decided on in 7.

**6. Moving, connecting and adding.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/moving.spec.mjs`, and run in three browsers.

| Criterion | How it was shown |
|---|---|
| With the mouse and by keyboard | Moving: "a card is dragged …" and "Alt with an arrow moves a card …". Connecting: "the dot of a card …" and "a card is connected by keyboard …". Adding: "Enter adds a dropped file …", "a loose file finds its card by keyboard alone" and "a new card is added by key …" |
| Undone in one step | Each of those tests ends with one undo, except the one for the dot. Two undos take back a file that was checked: one for each action |
| Only a person moves a placed card | "Alt with an arrow moves a card, and only tidying up moves it back". `arrange.test.ts` covers the rest |
| Outside every problem | "outside every problem a card goes back, and Esc cancels a drag" |
| `Enter` with nothing filled in | "Enter adds a dropped file, and what was guessed is marked until it is checked", and `adding.test.ts` |
| Looks like `casebook-adding.png` | Compared by eye, screenshots with the pull request |

Frames per second while dragging a card, on the board with 200 cards and 50 threads, by hand in Chromium on an M1 Max: 60 or more with threads that hang, and 40 or more in low effects with the CPU slowed four times.

The AI of the demo is made up. It fills in what is left open after a moment, and says that it doesn't read anyone's own files. For a loose file it only says which card fits, because `core` doesn't let an AI connect anything by itself.

The backend in the browser now refuses links that `core` refuses, and a hypothesis without a run.

**7. Suggestions, questions and Reconcile.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/suggestions.spec.mjs`, and run in three browsers. The others are in `web/src/api/fake/suggestions.test.ts`.

| Criterion | How it was shown |
|---|---|
| Accepted as open, never confirmed | "suggestions are reviewed by keys, and one undo brings one back", and "an accepted idea is on the board as open, by the person, and one undo takes it back" |
| All four parts of AskToShow | "a request to show something is refused without its …", for the three that are written. The fourth is the card itself |
| Accept, deny, the rest and everything back | "Reconcile runs, is decided on by keys, and is taken back as a whole", and "accepting the rest settles all of it, and taking it all back restores the board" |
| Answers, and waiting in line | "the AI answers with its files, while the board can be used", "an answer cites files of the card, or says what it would need", and "without an AI a question waits in line, and Stop takes it out" |
| Nothing blocks, and Stop | "the board can be changed while a job runs, and Stop ends it without a trace", and "a stopped Reconcile leaves the board alone" |
| Looks like `casebook-ai.png` and `casebook-reconcile.png` | Compared by eye, screenshots with the pull request |

**Decided for Ahmed** while building:

- The first line of an AI's reason is its headline, if more lines follow. A suggestion has no field for one.
- No single key shows something to the client. `A` only goes to the button, and "Accept the rest" never includes it.
- Answering a question starts no recheck. The prototype does, but `core` has no link from a question to what depends on it.
- A decision in Reconcile is taken back with Undo or with "Take it all back". Rows have no undo of their own.
- "N for you" counts suggested cards and open questions, as in the drawing. What Reconcile asks is counted on its own button.
- The switch that takes the AI away exists only in the demo.
- "Gone" stays on a symptom that the new run no longer has. The card still shows how bad it was.
- In the review, `A`, `D` and `S` first come back to the suggestion if someone went to another card.
- Undo gives back the title, the text and the measurement of a card separately, and refuses what was changed again since.

**8. New run, the ready page.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/ready-run.spec.mjs`, and run in three browsers. The empty and the reading page are in [plan 6](06-upload.md).

| Criterion | How it was shown |
|---|---|
| Looks like `casebook-new-run.png` | Compared by eye, screenshots with the pull request. What differs is listed below |
| A broken file | "a broken file has to be decided about, and an unknown one offers a way on" |
| Phases by keyboard | "the phases are moved by keyboard, and the results follow", and "an edge is dragged with the mouse" |
| Over the SLA | "changing the SLA changes what is over it". A phase over it is red in the table |
| Averages in the chart and the table | "the numbers of a phase are the averages of its points", in `web/src/ui/measured.test.ts`. The chart draws the same points |
| SLA of a first run | "the first run of a campaign asks for the SLA once" |

**Decided for Ahmed** while building:

- `RunChart` is SVG and uPlot isn't added. The design allows both, and SVG takes its colours from the theme by itself.
- Users are purple and response time is teal, as in the report. The drawing of New run has other colours, but `COMPONENTS.md` says that a colour never changes its meaning.
- The names of the lines stand under the chart, where the values of one moment show too.
- A first run shows the empty SLA form first, above the phases. With a last campaign in the project, its SLA is filled in, to confirm or change. That state is only in the gallery.
- "See it as a first run" exists only in the demo.
- Moved phases can go back to the guess with one button.
- "Put it on the board" leads to the board, where Reconcile already waits with the files of this run. The demo keeps nothing that was changed on the page.
- `LineWork` comes with the report, the first page that shows it.

**9. Report, internal version.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/report.spec.mjs`, and run in three browsers. The others are in `web/src/api/fake/report.test.ts`.

| Criterion | How it was shown |
|---|---|
| Looks like its drawings | Compared by eye with `casebook-report.png` and `casebook-report-results.png`, and the empty page with the prototype. Screenshots with the pull request. What differs is listed below |
| Marker in open, ruled out and question cards | "nothing that is open, ruled out or asked is found in a report", and in the browser "a report is written from what is proven, and read by its outline" |
| Averages of the chart and the table | "the averages of every chart are those of the table under it", for all seven runs and every scenario, without the time that is left out |
| "Update" and own words | "an update leaves someone's own words alone, and they stay marked until looked at", also when the update no longer rests on that card |
| Reopening | "reopening a card marks every sentence that rests on it, and an update takes it out", and in the browser "own words stay, and a reopened card marks what rests on it" |

**Decided for Ahmed** while building:

- The table of a run ends with "Other pages" and "Everything", and the one of a scenario with "All steps". The chart counts every request, so only then can its averages be compared with the table.
- The dates are those of the demo's board, 9 to 21 September, and not those of the drawing. The same goes for the times of Stress 2 and Peak. Four values on the demo's board changed to agree with the report.
- A sentence is only written while every card behind it is proven. If someone reopens a card, "Update" takes out its sentences or writes them without it.
- When a person changes the words of a confirmed cause, or of a hypothesis or recommendation behind it, the report uses those words instead of its fixed sentences.
- A sentence in someone's own words stays marked after an update, until they press "Still true" or change it.
- `Esc` leaves a paragraph and keeps what was typed. "Back to the written text" takes it back. A paragraph left empty gets its words back.
- The text of a recommendation is a paragraph like any other, so it can be edited too.
- The dots of the timeline are square for runs over a limit, because colour alone may not say it.
- The text doesn't write itself in front of the reader, as it does in the prototype.
- Below 1280 pixels the outline is hidden. Below 1024 pixels, what a sentence rests on stands under the report.

**10. Client version and export preview.** Checked on 2026-12-28 on macOS. The browser tests are in `web/e2e/client.spec.mjs`, and run in three browsers. The others are in `web/src/api/fake/report.test.ts`.

| Criterion | How it was shown |
|---|---|
| Nothing until ticked, and only what is checked | "the client version shows no finding and no recommendation until someone shows them", and in the browser "nothing is in the client version until it is ticked" |
| Marker in hidden, open, ruled out and question cards | "nothing hidden is in the client version or in any preview of it", for the text, the board it is made from, every slide and the Markdown. "the client reads of every broken limit, and not that a cause is kept back" |
| One dialog for all, without Undo | "nothing is in the client version until it is ticked", and "one finding is shown and hidden again" |
| Order of the slides | "the slides come in the order that the design gives", for every run and for only what matters |
| A gap that nothing explains | "a gap that nothing explains is reported, until a sentence mentions it", and in the browser "what to look at before sending is said here and in the export" |

**Decided for Ahmed** while building:

- The client version follows the board: what someone hides or reopens is gone from it at once, without "Update". It covers the same runs as the internal one.
- Ticking a finding also shows the checked cards that lead to it, and the links between them. The dialog lists them all. Hiding it takes back what no other finding needs.
- The dialog lists what is shown, and no "Undo" follows, although the drawing has one. A client may already have seen it.
- Evidence files stay with the team, so the client's slides have no pictures of them. The charts and tables of the runs are there.
- The summary names only problems that are shown. Without them, it says how many limits are broken.
- Time that is left out of the numbers isn't explained to the client until its cause is shown, or the neutral sentence is added.
- Someone's own words that name a hidden card, or one of its measured numbers, are reported, not blocked. So are words that still say what the board no longer does.
- While a cause is hidden, the client reads the measured result without the reason for it.
- The neutral sentence about left out time can be taken out again with "Take it out".
- In a paragraph, `Esc` leaves the text, and a second `Esc` goes to the heading beside it.
- The AI asks for the card it already asks for on the board, and not for the one in the drawing.
- Saying yes to the AI opens the same dialog, because the way to the finding is shown with it.
- The dialog also gives the sentences of the report, which say more than the cards do.
- The client's files leave out empty parts, and never say "client version" or that something is hidden.
- With more than four conclusions, a second slide follows.
- "Only what matters" is the two compared runs. Without two, it is the run that broke the most limits.
- Markdown is shown as the file will be, so `react-markdown` isn't added.

## Noticed, not done

- The demo's report says that 30 requests failed because of the slow checkout, as in the drawing. Its table has far more failed payments.
- `report.md` shows the assumption behind an unanswered question next to the report. Questions have no field for one, and no drawing shows it.
- New measurements make older suggestions about the same cards out of date. In the demo the AI reads them again during Reconcile. The server needs a way to do that.
- "Take it all back" takes back the measurements and every decision on them. The server has no such action yet.
- A new problem from Reconcile comes first and moves all the others.
- A problem that Reconcile connects to a known cause gets its thread, but its line under the name doesn't say what explains it.
- On windows narrower than 1024 pixels, the project's name on the board is cut.
- On a Mac, turning a mouse's wheel slowly may move the board instead of zooming. Only a real mouse can tell.
- A search that finds nothing fades every card and says nothing more. The drawings have no words for it.
- The React Compiler skips `Card`, `Button`, `Icon`, `List`, `Password` and `TextField`, because it can't read a default value inside braces. It does no harm so far, and the build doesn't say it.
- When an answer takes longer than 30 seconds, the change may have worked although the page says otherwise. If it was a refresh, the person has to log in again. Losing the connection did the same before.
- `just release` doesn't check that the tag matches the version in `Cargo.toml`, which is still 0.0.0. The About page and `redthread --version` show that number.
- No task builds the Settings page.
- The italic of Old Standard TT is in `design/fonts/`, but no style there uses it.
- With "reduce motion" on in the system, the board starts in low effects. Switched off there, threads hang but still don't move.
- A thread over a hidden step runs between the visible cards, says `domain.md`. The browser never hears of a hidden step, so the server has to say it.
- What the AI fills in is a step of its own on the person's undo list in `core`. The board promises one undo for a file and what the AI added to it, so the server has to take back both.
- A form closes before its file is uploaded. If the upload fails, what was typed is lost.
- Zoomed far out, a card can't be dragged. Dragging moves the board there.
- A link between two cards in one column runs behind the cards between them.
- `HANDOFF.md` draws a link between a question and a hypothesis. The rules of `core` have no such link.
