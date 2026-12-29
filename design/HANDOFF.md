# Design handoff

The look and behaviour of the front end, agreed on a clickable prototype. Where this folder and `docs/` disagree, this folder is newer. The first job is to bring `docs/` in line, so each fact lives in one place again.

## What is here

| File | Use it for |
|---|---|
| `HANDOFF.md` | What was decided, what changes in the docs, how each screen behaves |
| `STYLE.md` | Colour, type, space, motion and wording rules |
| `COMPONENTS.md` | 49 components: when to use each, what it needs, keys, which Base UI part |
| `reference.html` | Every component and state, with a theme switch. Open it in a browser. Slides are the one exception: see the export in the prototype. |
| `KEYBOARD.md`, `CONTRAST.md` | All keys and focus rules. All measured colour pairs. |
| `theme.css` | Tokens for Tailwind 4, three themes, fonts |
| `components.css` | The exact CSS behind `reference.html` |
| `icons.json`, `contrast.json`, `fonts/` | Icon paths, colour pairs for a test, typefaces with their licences |
| `prototype/index.html` | The clickable prototype. `#casebook-4` opens the full board: theme, then screen 1 to 10. |
| `screens/` | Screenshots, if you can't open a browser |

`local-data/team-style/` holds the team's own logo and slide colours. It is not in git. Nothing from it goes into the repo, a test, a screenshot or a commit message. The app reads a team's slide style from its configuration.

**The prototype is a picture of the behaviour, not code to copy.** It is plain JavaScript with made-up data, no server and no tests. Screens 1 to 3 (small boards) are early drawings; 4 to 10 are what was agreed. All numbers and names in it are invented.

## Decisions

Add these to `docs/decisions.md`. The right column is what each one replaces.

| Decision | Why | Replaces |
|---|---|---|
| Three themes: Casebook (default), Clean, Detective. Each person picks one. | People like different things; the work is the same | One detective theme on every screen |
| The detective idea lives on the board. Other pages only take its typefaces and colours. | It is a work tool, not a game | Office door, filing cabinets, case folder, typed sheets, "revoked" stamp |
| Light versions come later | Three finished dark themes first | Light and dark in v0 |
| One wording for everyone, in plain words | Testers, developers and managers read the same board | The Detective and Plain tones |
| Cards sit in problems: named groups on the board | A full board is unreadable without them | A flat board |
| The board arranges itself and never moves what a person placed | Order without losing someone's setup | - |
| Suggestions and open questions are dashed cards on the board. "For you" filters to them. | They make sense next to what they are about | The question tray, and suggestions shown only as a count |
| Evidence is drawn by the app from a short spec. The AI names the file and the lines, the system reads the values. | A drawing can't show something the file doesn't say | - |
| "Add it" is one click. The AI fills what was left open, marked until someone checks it. | People are in a hurry | - |
| Nothing unproven goes into any report or export | A consultant should never appear unsure | "Ruled out" and "Open questions" sections |
| Every run and every scenario gets a chart, then a table | That is how the team reports | Tables only |
| The report view follows the theme, the export always uses the team's style | - | "Exported reports always use the light version" |
| A person or robot icon shows who made a card | Initials don't say whether it was an AI | Initials in the corner |

## Changes to the docs

Only these. If something else looks outdated, list it, don't change it.

**`frontend.md`** (most of the work)

- *Text:* one wording. Keep the text files, the operator override and the rule about placeholders. Humour stays only in the deletion messages in `domain.md`.
- *Theme:* replace the table of screens with the three themes and the rule that the detective idea stays on the board.
- *Light and dark:* replace with the themes: one set of components, tokens per theme, the canvas and charts read the same tokens, saved per user, Casebook by default. A light version is later.
- *Motion:* replace the durations with the five tokens in `STYLE.md`. The only milestone animation is the thread drawing itself. Keep "never block input" and "any key skips it".
- *Around the board:* the top bar, the corner tools and the map.
- *How the board is drawn:* no cork image. Casebook has dots, Clean is flat, Detective has a brown gradient. Threads hang between pins in Casebook and Detective, and are plain curves in Clean.
- *Board:* problems, card states, stacks and fan, three zoom levels, assisted moving, links only on selection, suggestions as cards. Remove the paper tags, the rubber stamp for accepting and the notepad.
- *Authorship:* person and robot icons, initials only in discussions. History is a tab on each card; the board-wide history mode stays as planned.
- *Performance:* load only the typefaces of the chosen theme.
- Add a section on keyboard and accessibility, pointing to `design/KEYBOARD.md` and `design/CONTRAST.md`.

**`report.md`**: structure and rules as in [Report](#report) below. Remove sections 6 and 7.

**`domain.md`**

- The node type table: replace the "Look" column with the kinds in `COMPONENTS.md`. Evidence stays a node in the data. On the board it is a file stacked under the cards it is linked to, not a card of its own.
- Add problems, card positions and the fields in [Data model](#data-model).
- The app says "Client" where the docs and code say "Public". Same level.
- Deleting a project: keep the words, drop the burning case file.

**`product.md`**: the board line in the v0 scope; the principle "Anything unsupported is labelled as a hypothesis" becomes "stays out of the report".

**`tasks.md`**

- Task 2 also sets up `design/theme.css`, the typefaces and the components that login and sessions need.
- Task 7 includes the [data model](#data-model) points.
- Phase 2 and "v0 is done when": every screen works in the three themes, by keyboard alone, and passes the accessibility check. Remove light and dark.
- Don't renumber anything. Other documents refer to the numbers.

**`quality.md`**: replace "in light and dark" with "in the three themes". Add the tests in [Tests](#tests).

**`architecture.md`**: the "UI animation" row, and `theme/` in the layout. Check that OFL-1.1 and Apache-2.0 are allowed for typefaces.

**`mcp.md`**: an agent sends a drawing spec, never values or SVG. `get_report_context` returns confirmed items only, plus the limits that have no confirmed cause. The `write-report` skill follows the new rules.

**`CLAUDE.md`**: a line in the table for `design/`, and the rule that no size, corner, shadow or font is written in a component either.

## Data model

Task 7 fixes the board types and the op log, and changing them later is expensive. These points come from the design and aren't in the schema yet. Work them out in the plan for task 7 and get them approved there.

1. **Problem:** an id, a name, a place on the board, and its cards. Every card is in exactly one. Created, renamed, moved and merged through ops. A new incident starts one or joins an existing one.
2. **Position:** optional, and relative to the problem. Empty means the board arranges the card. Set means a person placed it. This way arranging writes nothing to the op log, and "never move what someone placed" is easy to check.
3. **Evidence spec:** the kind of drawing (`curve`, `log`, `trace`, `values`, `bars`, `heat`, `plan`, `code`), the file, and the lines, columns or time range to read. Plus an optional freehand mark on top.
4. **Evidence that takes no side:** a file can speak for a card, against it, or neither. The schema only has `supports` and `contradicts`.
5. **Filled in by the AI:** per field (side, sentence, time), until a person confirms or changes it. `TimeSource::Ai` already does this for time.
6. **Recommendation status:** open, done and worked. Also the effort, and the values before and after.
7. **Answer on a question:** the text, who gave it, and a suggested answer from an AI.
8. **Report paragraph:** its text, the cards it rests on, the version of the board it was written from, and whether a person edited it.

Pending proposals stay proposals in the data. The board only draws them as dashed cards.

## Behaviour

### Board

- Problems fill a board of 16 to 9, each as wide as its columns of cards. Inside one, cards run from left to right: symptoms and changes, hypotheses, root causes and questions, recommendations and notes. Cards are 280 wide.
- A problem shows its name, how many cards wait for the viewer, and "Explained: ..." once a root cause is confirmed.
- **Zoom.** Above 62% cards show everything. From 62 to 34% they show the icon and a larger title. Below 34% they are coloured blocks. Problem names grow as you zoom out and the cards make room for them, so text and cards never overlap.
- **Links.** Only red threads show by default. Selecting a card shows its own links and fades cards that aren't connected. A thread into another problem shows only while one of its cards is selected.
- **Red thread.** Only when every card on the way is confirmed.
- **Top bar.** Project name, runs, search, "N for you", AI, Reconcile, Write report. Picking a run or searching fades the rest, it never hides cards.
- Corner: map, zoom, fit, loose files, add card, keys, and "Tidy up" when something was placed by hand.

### Moving and connecting

- Drag a card and a dashed place shows where it lands. Cards in the way move aside, and move back if you go elsewhere. Alignment lines help.
- Cards someone placed stay put. "Tidy up" arranges the rest and offers to move those too.
- Dropping a card on another problem moves it there. Dropping it on the empty board puts it back and says why.
- Pull the dot on the edge of a card to another card to connect them. Only cards that fit light up. If both directions make sense, a menu asks with full sentences. If two cards can't be connected, a toast says why.
- Everything can be undone, one step per action.

### Stacks and the fan

- Files sit under their card. Their sheets slide out when pointed at. Hovering for 200 ms, tapping or `F` fans them out like a hand of cards. Picking one opens the card at that file. The fan closes when the pointer leaves both.
- Failures that follow from a symptom are stacked and fanned the same way.
- With more than 10 cards, the tenth says "+ 179 more" and opens the card at the whole list.

### Opened card

- A side panel, 560 wide, next to a board that stays usable. Full screen on a phone.
- Title, one sentence, decisions, then three tabs. **Evidence** also holds why the AI thinks so, all runs, what would settle it and the connected cards. **Discussion** and **History** are the others.
- Ruling out needs a reason, in one line.
- Reopening a confirmed card marks every sentence in the report that rests on it.
- An item can only be set to Client once it is checked. If not, the panel says so.

### Adding

- Files dropped or pasted anywhere become loose files, or go straight onto the card under them. The app guesses the card, the time and the side.
- The form asks where it goes, what side it speaks for, what it shows and when. Nothing is required, and `Enter` adds it.
- The AI fills the rest and marks it "Filled in by the AI", with "That's right" and "Change". If another card fits better, it offers to move it.
- A file that speaks against something confirmed flags that card "Check again". It changes nothing by itself.
- `N`, "+ Add card" or a double click makes a new card. Notes start private.

### AI

- A card being read shows a moving line on top and what is being read. The tray lists running jobs with their steps and a Stop button. Nothing blocks.
- Suggestions are reviewed one by one while the board flies to each: accept, deny or later. Accepting puts it on the board as open, never as confirmed.
- Every answer cites its files. If it can't know, it says what it would need.
- Without an AI everything works. Questions wait in line, and the tray says so.

### Projects

- Everybody starts here. Projects are boxes, two beside each other, with their campaigns as links, so a campaign is one click away. New ones are made in a dialog.
- The name of a project opens its page, for renaming and deleting.

### Campaign

- One table: a column for each run and a row for each user action with its p90, so that it shows which run broke what and whether the fix helped. The newest six runs with files have a column as soon as they have numbers. All others are listed below, each with what it waits for or why it has none.
- What breaks a limit is filled, bold and has an icon. The numbers are the ones on the page of the run. It never says which run is better, because the load differs.
- Without a run, the page is the place to drop files. They make the first run and open it.

### You

- Two columns: the look and the movement on the left, and on the right where this person is logged in, their AI agents and the password. It fits one screen.

### New run

- One page: drop everything at once. Each file shows its progress and what was read from it, and the results appear as soon as they can.
- Broken or unknown files stand on top, explain themselves and offer to leave them out or use them anyway.
- Phases are guessed and can be dragged. SLAs come from the campaign. Everything guessed is listed with a way to change it, and nothing has to be answered.
- "Put it on the board" doesn't change existing conclusions. That is what Reconcile is for.

### Reconcile

- New measurements go straight in. Everything that changes a conclusion waits for a decision: worked, stronger, weaker, connect, merge, file found, reminder.
- Each proposal shows before and after and the reason, and the board flies to the card, which carries a tag.
- Accept or deny one by one, accept the rest, or undo everything.

### Report

- Written from the board, section by section: summary, how we tested, results, findings (one per confirmed cause), recommendations. Without an AI it uses the fixed sentences.
- **Results.** Pick a run and a scenario. Chart first (users, response time, hits, errors), then what stands out, then the table with broken limits in red. The averages in the chart and the table must match. Time left out of the numbers is shaded.
- **Only proven things.** Open ideas, questions and ruled out ideas never appear, in no version. If a limit is broken and no cause is confirmed, the report gives the number and the limit and says nothing about why. The editor sees these listed as "Limits without a cause".
- Each sentence shows the cards it rests on. Pressing one opens the evidence beside the text.
- Every paragraph can be edited in place. Once edited it belongs to the person, and "Update" leaves it alone.
- If a card behind a sentence changes, the sentence is marked. A new run offers an update.
- **Client version.** No finding or recommendation shows until someone ticks it, and only checked ones can be ticked. Hidden parts show as dashed lines to the editor only. The summary may only use what is shown. Edits in one version don't carry over to the other.
- Before sending, the app checks for contradictions, for example a gap in a chart that nothing explains, and offers a neutral sentence.
- An AI that wants something shown uses the four-part request in `domain.md`.
- **Export.** What the app has today, and the order of its slides, is in [report.md](../docs/report.md#export). The full export: PowerPoint, PDF or Markdown; for us or for the client; every run, or only what matters. A preview shows every slide. Order: title, content, summary, design, test overview, then for each run a divider, chart and table for the whole run and for every scenario, then before and after, observations, conclusion, recommendations.

## Not designed yet

Login, sessions, projects, campaigns, members, settings, the parse results view with the script tree, board-wide history mode, light themes.

Until a drawing arrives, build login and sessions from `COMPONENTS.md`: the page on `surface-board`, one box on `surface-panel` with TextField, Password, Button and Notice, and sessions as a List with a Dialog before revoking. No illustrations, no special effects. Don't design the others; ask.

## Building it

- Move `theme.css` and `fonts/` to `web/src/theme/`. From then on that is the source, and the copies here can go.
- Put `data-theme` on `<html>` before the first paint.
- Use only token names in classes: `bg-surface-panel`, `text-ink-muted`, `rounded-m`, `text-lg`, `shadow-float`, `duration-(--speed-fast)`, `h-(--control-m)`, `z-(--layer-dialog)`. Tailwind's own colours, sizes, corners and shadows are switched off on purpose. Spacing keeps Tailwind's scale; use 0.5, 1, 1.5, 2, 3, 4, 5, 6, 8 and 12.
- A component never asks which theme is on. Only cards, evidence files and the thread have rules per theme.
- The canvas and charts read the variables with `getComputedStyle`, again whenever the theme changes.
- A component is done when every state from its page works in all three themes, by keyboard alone, with reduced motion, and with no accessibility findings.
- Settle in the plan of the board task: only the browser knows how tall a card is, so where the arranging runs has to be decided there.

## Tests

- Every pair in `contrast.json` meets its value in all three themes
- An automatic accessibility check on every screen and theme finds nothing. Cards faded by search or selection are excluded.
- The board works without a mouse: move between cards, open, fan, connect, move, undo
- Text and cards don't overlap at any zoom, on the forty-incident board
- Arranging never moves a card a person placed
- Put a marker in open, ruled out and question cards, then find it in no report and no export
- The averages of each chart match the table next to it
- A lint rule refuses hex colours and arbitrary sizes in components
