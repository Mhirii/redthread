# Front end

Theme, motion, board, performance, and the locked tooling.

[design/](../design/HANDOFF.md) shows how the screens look and behave. The files in `docs/` hold the rules, and win where the two disagree, even though `HANDOFF.md` calls itself newer. Where a screenshot and the text there disagree, the text is right. Its part "Not designed yet" lists the screens without a drawing and what to do about them.

Desktop only, in current Chrome, Edge, Firefox and Safari. English only, for the app and the reports, with French possible later through the text files.

## Text

- All text lives in text files, none in the code: UI, dialogs, notifications, errors, emails later, and the report's fixed sentences.
- An operator can change any of it with their own file, which holds only the lines they want to replace. No rebuild, no editor in the UI. [How it works](architecture.md#the-operators-own-text).
- One wording for everyone, in plain words that a tester, a developer and a manager all understand. A file is a "file" in every theme. The rules are under "Words" in [STYLE.md](../design/STYLE.md).
- Humour only in the messages about [deleting a project](domain.md#deleting-a-project) and on the [loading screen](#performance), never when something fails.
- A replaced line must keep its placeholders, such as the project name or the number of runs. The server checks the file at start, reports bad lines and uses the original for those.
- Only a few lines, such as hints, can be emptied. The others can only be reworded, above all what a deletion removes, what a publish shows to the client, and errors.
- MCP tool names, statuses and op names are not text and never change.

## Theme

Each person picks one of three themes. It is saved per user, and Casebook is the default. The words, sizes and behaviour are the same in all three.

| Theme | Look |
|---|---|
| Casebook | Dark blue, pins and hanging thread |
| Clean | Near black and flat, with no decoration on the board |
| Detective | A brown board, where each kind of card is its own piece of paper |

- All three are built. A light version comes later.
- Detective's cards stand straight. The design tilts them a little, but that blurs their text while zooming and moves the pins off the edge.
- **The picker is on the page "You" (`/sessions`).** The server keeps the choice, so it is the same on every computer, and `GET /api/me` says it after the login. The browser remembers the last one, so the loading and login pages have it too.
- **The detective idea lives on the board.** Other pages only take its typefaces and colours.
- **One set of components, with tokens per theme.** A component never asks which theme is on. Only cards, evidence files and the thread have rules per theme. The PixiJS canvas and the charts read the same tokens.
- No colour, size, corner, shadow, duration or typeface is written directly in a component. [theme.css](../web/src/theme/theme.css) holds the tokens and the values of each theme.
- Spacing keeps Tailwind's scale, where 1 is 4 px. `STYLE.md` names the same steps in pixels.
- Tables, forms, numbers and errors stay in a plain readable font, buttons look like buttons, and contrast meets WCAG AA. Handwriting fonts are for titles and short labels only.
- The report on screen follows the theme. [Exports](report.md#export) always use the team's style.

## Motion

Motion shows what changed or where something went. The more often something happens, the faster it is.

| Token | For |
|---|---|
| `speed-fast` | Hover |
| `speed-base` | Things that open |
| `speed-slow` | Things that move on the board |
| `speed-thread` | The thread being drawn |
| `speed-loop` | Signs of waiting, such as the moving line on a card that an AI is reading |
| `speed-wait` | How long something takes before it shows that it is waiting |
| `speed-spin` | One turn of the spinner in a button |
| `speed-sweep` | One turn of the stopwatch on the loading screen |

- Animations never block input. The action happens at once and the animation follows it.
- The only milestone animation is the red thread drawing itself. Any click or key skips it, and it never replays by itself.
- Thread sway isn't on a timer; it settles by itself while the user keeps working.
- With reduced motion, everything is simply there, unless the person chose otherwise: "Movement" is "As my computer says", "Always" or "Never", beside the theme and in the list of keys. This browser remembers it. While nobody chose and the computer asks for less, the board offers once to turn it on.
- `data-motion` on the page says `full` or `none`. Style sheets go by it and never by `prefers-reduced-motion`.
- A card lands when it is added, accepted or dropped. The board glides when it arranges itself, and its threads come back at the end. When a root cause is confirmed, the seal lands and then the thread draws itself. A panel that closes slides out as a picture, so the board has its room back at once. A board that just opened shows none of it.
- A stack slides its sheets out as soon as it is pointed at, before it fans out. The file that someone picks comes forward while the others fold back.
- Judge it after an hour of real use, not on first sight. If something gets annoying, shorten it or remove it.

## Around the board

- **On every page** (`ui/PageBar`): Redthread, the way here, inside a campaign "Runs", "Board" and "Report" (not for a viewer), the page's main button, and "You" (the sessions page, which also leads to the demo boards and "About").
- **Top bar:** campaign name, runs, the three links, search, "N for you", AI, Reconcile, and Write report until it is written. Picking a run or searching fades the other cards and never hides them. With more than seven choices, the runs are a list instead of a row. "For you" filters to the suggestions and questions that wait for this person.
- **The whole test:** with a run chosen, its chart is under the bar, with a bar for each of the first three symptoms on the board that have a time. Pressing one opens its card, and an opened card marks its time. The others are in a list. It can be hidden, which this browser remembers. Clients don't get it.
- **Corner:** map, zoom, fit, undo, redo, loose files, add card, keys, and "Tidy up" once something was placed by hand.
- The switch for the board-wide history mode comes with that mode. It isn't designed yet.

## The page of a run

- **On top:** one sentence says how it went (`ui/runSays`), beside four numbers. It never sounds like a pass when a limit wasn't checked, or while something newer is being analyzed.
- **Whether the test can be used** (`ui/trustOf`): one line under that sentence, about the test and never about the application. It says "Don't rely on these numbers" or "Read these numbers with care" with a reason, or that nothing speaks against the test, and never "trusted". Failures of the load generator itself only say "Don't rely" when the run would keep its limits without them, or when they are at least half of all failures and there are no limits. The wait before a user starts the script again is no pause. Behind it are all reasons and what nobody could check, such as without a log.
- **What happened:** the whole test in one chart, with the limit, the failures and a numbered bar for each of the first six problems. "What went wrong" lists them all, and pointing at one, or focusing it, marks its time in the chart.
- **Files and settings:** opens by itself while something needs a decision or nothing was analyzed yet. Whoever works there stays there when results come.

## Where things stand

- A problem is as wide as its columns of cards, and one at least. One that is a single card wide has its name on two lines.
- Problems go to the highest free place, in their order, on a board as wide as fills 16 to 9 best. That shape is the same for everyone, whatever their window.
- What a person placed never moves. The rest can move when a card is added. The problem that a card is dropped in stays where it stood, and counts as placed when it would have moved.
- A card shows two lines of its text and three of its name. All of it is in the opened card.

## How the board is drawn

From back to front:

1. **Background:** dots in Casebook, flat in Clean, a brown gradient in Detective. No image, and nothing to compute.
2. **Cards:** React Flow nodes, normal HTML, so text stays sharp and editable.
3. **Red threads:** one transparent PixiJS canvas that follows the board's camera. Threads hang between pins in Casebook and Detective, and are plain curves in Clean.

Other links, and a thread into another problem, run under the cards, so that they never cross a text. They are SVG on the board itself. So are all red threads below 34%, where they are plain curves, and in low effects.

- In Clean, a red thread runs from the edge of one card to the edge of the other, so there is no canvas, no PixiJS and no WASM. A newly confirmed one is simply there.
- The canvas and the lines ignore the mouse. Once links can be clicked, clicks go to invisible, wider React Flow edges beneath.
- In Casebook and Detective, pins sit at the top edge of cards. Threads avoid crossing a card's text where they can.
- Thread physics and drawing run outside React's render loop.

## Performance

It must be usable on an old office laptop.

- **Draw nothing unless something moves.** An idle board runs no animation loop.
- A thread's simulation sleeps once it settles. Only threads on screen are simulated.
- Cards off screen are not rendered (`onlyRenderVisibleElements`).
- Zoomed far out, cards become coloured blocks.
- Charts receive small, pre-aggregated series from the server, never raw samples.
- Load only the typefaces of the chosen theme.
- **Low-effects mode:** plain curves instead of physics, and no shadows. It uses SVG, so it also covers machines without WebGL. It switches on when frames are slow or nothing moves, and there is a manual switch. Every feature still works.
- The switch is in the list of keys on the board until there is a page for settings. This browser remembers it, because it depends on the computer and not on the person. It wins over the other two reasons. Without WebGL it is always on.
- PixiJS and the WASM file load after the cards are there, and never in low effects.

Targets, on a board with 200 cards and 50 threads:

- Idle: no frames drawn
- Dragging and panning: 60 fps on a normal laptop, at least 30 fps in low-effects mode with the CPU throttled 4x

## Board

The details are under "Behaviour" in [HANDOFF.md](../design/HANDOFF.md#behaviour).

**Problems**

- Cards sit in [problems](domain.md#problems), named groups that show how many cards wait for the viewer and, once a root cause is confirmed, what explained them.
- The board arranges itself and never moves a card that a person placed. During a drag, cards in the way move aside, and move back if the person goes elsewhere. Undoing the move puts them back too.
- **Arranging runs in the browser**, because only the browser knows how tall a card is. Only a place that a person gave is saved.
- "Tidy up" arranges the rest, and offers to move the placed cards too.
- Renaming and merging a problem is one form, opened from its name or from any card in it.
- Dropping a card on another problem moves it there, and so does "Part of" in the opened card. Two cards are connected by pulling a line between them, and only cards that fit light up.

**States**

- Suggestions and open questions are dashed cards, next to what they are about. Clicking one never accepts it.
- Accepting a suggestion puts it on the board as open, never as confirmed. Its other answers are deny and later.
- Confirmed cards are solid. Ruled out cards stay, greyed out, and struck through, or stamped in Detective.
- Every state has a word or a shape, never only a colour.
- Without a built-in AI, questions to it and rechecks go to the request queue and show as waiting. An AI counts as connected for 5 minutes after its last call, and as listening for one minute, because an agent that waits for requests calls again within that time. The page asks every 5 seconds. The tray says that one is listening, or when the last one was here. The rest of what it does comes over the stream, only to the person who asked. Nothing shows a percentage, because an agent doesn't know how many steps come.

**Stacks**

- Files sit under their card, with a count, and fan out like a hand of cards. Picking one opens the card at that file.
- A fan has at most 10 cards. When one is raised, all on its right move 24 px further, so that no strip beside it is too small to click. With more, the tenth says how many are left, and opens the card at its table of failures, or at its files, with all of them. Files come first, in their order, in at most six places when something failed too. Then comes what failed most, then what never ran the most.
- With more than 10, the requests of one user action are one card, with how many there are and the sum of their failures. Which action a request is in comes from the result of its run, loaded when someone reaches the card. Until it is there, each stands alone. The table in the opened card keeps them together.
- What failed after another failure is stacked and fanned the same way, with a count. What never ran after one is counted beside it. No card says which request it was.
- "Add it" adds a file in one click. What the AI then fills in is marked until someone checks it.
- A single file asks what it shows. Several at once are added without a form: onto the card they were dropped on, or as loose files.
- A file that speaks against something confirmed, and is newer than the confirmation, puts "Check again" on the card. Confirming again takes it away.

**Zoom**

- Above 62% cards show everything. From 62 to 34% they show the icon, a larger title, and a symptom's number if there is room. Below 34% they are coloured blocks.
- The names of problems grow as you zoom out, up to a point. From there a name takes two lines, and the line below it goes.
- The wheel of a mouse zooms. Two fingers on a trackpad move the board, and pinching zooms. Text and cards never overlap: if there is no room, show less.

**Links**

- Only red threads show by default. The card that the keyboard is on shows its own links. Opening one, with a click or Enter, also fades the cards that aren't connected.
- A thread into another problem shows only while one of its cards is selected.
- Suggested links are dashed. Guessed links have their own line style, different from confirmed and suggested ones.

**Red threads**

- A thread shows only when every hypothesis and root cause on the way is confirmed. Nothing else on the board uses the `thread` colour.
- In Casebook and Detective, threads sag under their own weight and sway when a card moves, using the `physics` crate.
- When a chain gets confirmed, the thread draws itself across the board.
- With reduced motion or low effects, the finished thread simply appears.

**What a symptom says**

- The card names the first request or action it is about and counts the others. The opened card starts with three names and shows every one when asked, and the phases with their times.
- The number without the failures it explains stands beside the full one.

**Opened card**

- A click or Enter opens the card in a panel beside the board. The board makes room for it, and stays usable. The camera shows the card with those it is tied to, the nearest first, as long as all of them can still be read. Esc, a click on the empty board, a search or another run closes it.
- What a card says is edited where it stands. Enter or leaving saves it, and Esc takes back what was typed. In the longer text, Enter starts a new line and Ctrl+Enter saves.
- Confirming also counts as checking, because whoever confirms has read it.
- Choosing Client for something that nobody checked or confirmed says so, with the button that helps. Otherwise it asks first and shows what the client will read. Links to cards that the client already sees are shown with it, and files never are.
- Its text shows three lines until someone asks for all or writes in it. Under it is one row: the decision first, then what the AI can do.
- The client is always shown every name and all of the text.
- If a card that the client sees is changed, the panel says that they still see the old text until someone checks it.
- "On the same clock" shows up to three measurements of the card on one time axis, when it has two or more over the same time.
- What an AI says in a discussion points at the file it rests on, or says that it gave none.
- Every change says what happened in a toast, with Undo. Undo and redo are also keys and two buttons. Something that was shown to the client offers none.
- A drawing is made from what the server read, in one of eight kinds. If the file doesn't have the lines, there is a sentence instead.

**Suggestions, the AI and Reconcile**

- The AI button says what the AI is doing. It opens a list of its jobs with their steps, what it found, and how many suggestions wait. Every job can be stopped, also while it waits in line.
- "Review them one by one" goes from card to card, with a bar that says why. A accepts, D denies and S leaves it for later. The keys do nothing while someone types.
- A request to show something to the client comes last. It has four parts: what they will read, why, what it means for us, and what happens if it stays hidden. No single key accepts it, and it can't be undone.
- A suggestion about something that changed since can only be denied.
- The card that the AI reads has a label with the current step, and a light along its top edge. In low effects the light stands still.
- Reconcile opens beside the board. What was measured is listed as added. What changes a conclusion waits for a yes or a no, with the old and the new sentence. The same keys work there. "Accept the rest" and "Take it all back" are one step each.
- Without an AI, Reconcile still measures. The rest waits in line.

**Authorship**

- A person or robot icon on each card shows who made it. An AI is always the robot, whichever one it is. No vendor logos.
- What an algorithm found has the robot too, with the words "Found by Redthread". Only what an AI found says "Found by AI".
- Initials only in discussions.
- Each card has a History tab. History mode, on demand, colours the whole board by author and shows who added, deleted or approved what, with the agent's name.

**The board of a campaign**

- `/campaigns/{id}/board` follows the server: one stream brings the whole board and then every change, and writes both into TanStack Query. When it ends, an ordinary request renews the login or says what is wrong, and a new stream opens. While that fails, a line says that the board isn't live.
- A person's own change shows at once, on top of what the stream brought, until the stream has it or the server refuses it. Accepting, undo and redo wait for the server.
- What the server can't do yet has no button and no key. `Parts` in `web/src/api/board.ts` lists what a board has.

**The demo boards**

- `/demo/checkout` and `/demo/incidents` show made-up boards from a backend inside the browser, linked from the projects and the sessions page. The first is the one in the drawings. The second has forty problems and long names. Both need a login, and nothing on them is saved.
- That backend applies changes by the rules of `core`. A test runs both on the same changes, made by `core`, and compares every step.

**A run that is read**

- `RunChart` draws users, response time, hits and errors. Each has one colour everywhere. It is SVG, stretched to its room, and its colours are the tokens.
- One moment of the chart is a slider, so the arrow keys and the mouse both say its values. That doesn't go through React.
- The edges of the phases are a slider too, on top of the chart, so the mouse and the arrow keys move them the same way. On a real run they move in steps of 10 s, and Page Up and Page Down in steps of 100 s.
- An edge is saved when it is let go, and by keyboard after each key. The phases move at once. Their figures stay as they were until the server has the new ones, and the page says so. If the server refuses, the edge goes back and the page says why.
- The page says when edges were moved by hand, and when they are set aside because the files or settings changed. Both have a way back to the guess. An edge that is let go where it was saves nothing.
- `RunResults` shows the numbers, the phases and the limits, on the page of a real run and on the demo, `/demo/checkout/new-run`. The pages around it stay apart, because only one has real files.
- Figures and verdicts come from the server. The browser never averages a percentile and never judges. The demo has no server, so its made-up run works them out itself, in the same type.
- The page asks every 2 seconds while a run is analyzed. Until then it shows the last result, and says what is still missing: the analysis, the limits, or a script. Without a script no limit is checked, and the page says that too.
- When the result has a comparison, it asks every 10 seconds for a finished one too, because another baseline, its phases, time left out of it or new limits can come from another page or person. The baseline itself and a campaign without one don't ask. They show such a change when someone comes back to the window.
- With a new result, it asks for the limits again, because they can be new as well.
- "Against the baseline" names the run it was compared with, and lists what is clearly better or worse, phase by phase. It names the phases that couldn't be compared, or says that nothing could. It has one line when the scripts differ, and one when the load does. The baseline itself doesn't have it.
- Time that is left out of the numbers is shaded in the chart, over the phases. A line under it says how much it is, when, and that a card on the board is the reason.
- Slowness that is no incident, such as "Slower with more users", stands under the phases.
- "Put it on the board" says what it waits for: a decision about a file, results, the limits, or the analysis. It adds a card for each new incident, leaves the others as they are, and opens the board.

**The report**

- The server writes it and says for every sentence which cards it rests on, which of them changed since, and whether a person wrote it. The page only shows that. What it says is in [report.md](report.md).
- The page of a real campaign, `/campaigns/{id}/report`, shows its sentences and what they rest on. The demo, `/demo/checkout/report`, has the parts that the server does not have yet. A reload of the demo starts over.
- Each paragraph is one editable block. It saves when someone leaves it.
- The version, the run and the scenario are in the address.
- The server leaves out what the client may not see. What is hidden comes beside the text, for the editor's dashed lines, and never inside it.
- `/demo/checkout/export` shows how an export will look. Its slides use the `deck-` colours and Montserrat, from `web/src/theme/deck.css`, which only this page loads. They don't follow the theme.

## Keyboard and accessibility

- Everything works without a mouse. The board is one Tab stop, and the arrow keys move inside it. [KEYBOARD.md](../design/KEYBOARD.md) lists the keys, where the focus goes and what a screen reader hears. It leaves out redo, which is Ctrl+Shift+Z.
- Every colour pair is measured in [CONTRAST.md](../design/CONTRAST.md): 4.5:1 for text, 3:1 for rings, field edges, threads and button fills.
- A component is done when every state works in every theme that is built, by keyboard alone, with reduced motion, and with no accessibility findings.

## Front end tooling

Locked. This exact set was built together and run in Chromium, with 200 cards on the board.

| Job | Choice | Version |
|---|---|---|
| UI library | React, with the React Compiler on | 19.3 |
| Language | TypeScript, native compiler | 7.1 |
| Build and dev server | Vite, on Rolldown | 8.4 |
| Packages | pnpm | 12 |
| Routes | TanStack Router, file-based and typed | 1.172 |
| Server data | TanStack Query | 5.108 |
| Client state | Zustand | 5.1 |
| Styling | Tailwind CSS, with our tokens as CSS variables | 4.3 |
| Dialogs, menus, tooltips | Base UI: accessible and unstyled, so the theme is ours | 1.10 |
| Charts | Plain SVG. uPlot once a chart has too many points for it | none, 1.6 |
| Long lists and the script tree | TanStack Virtual | 3.15 |
| Lint and format | Oxlint (type-aware) and Oxfmt | 1.99, 0.84 |
| Tests | Vitest, Playwright | 5.1, 1.66 |
| Board, threads, animation | React Flow, PixiJS, Motion | 13.1, 8.24, 15.0 |

**Where state lives**

- **Data from the server:** TanStack Query only. Never copied into Zustand. A request without an answer after 30 seconds counts as "can't be reached". Uploading a part of a file gets 10 minutes.
- **What the user is looking at** (run filter, selected card, history mode): the URL when it makes sense to share or reload it, otherwise Zustand.
- **Files on their way:** Zustand, because an upload goes on while its person looks at other pages. The server knows which parts it has, so a reload only loses the file itself, which has to be chosen again.
- **Anything that changes every frame** (threads, camera, dragging): plain memory outside React. Neither Zustand nor React state.

**Rules**

- No Redux, Axios, Moment, Lodash, CSS-in-JS or form library. Forms are few and small; React handles them.
- No hand-written `useMemo` or `useCallback`, since the compiler does it, unless a profile shows a need.
- No tool that needs TypeScript's old programmatic API. TypeScript 7 broke `openapi-typescript` in the test build, which is why types come from `ts-rs`.
- Oxfmt is still before 1.0. Pin it exactly and update it alone, so formatting changes don't mix with real ones.
- Each route loads its own code. PixiJS, React Flow and the WASM file load only on the board.
- Page size limits no feature. `just check` prints the size of the first load, with and without the board, and of the typefaces, and each pull request that changes the front end gives them, so that a jump is noticed. Each page loads only its own code.
- A loading screen covers what takes longer than a moment. It says what is really being loaded, in a detective's voice, and goes as soon as the page is ready. If loading fails, it says so plainly and offers a retry.
- Versions are pinned with a lockfile. Update them on purpose, together, once a month.
