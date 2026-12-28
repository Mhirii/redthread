# Components

What each one is for, what it needs, its keys, and what to build it with. See them all, in every state and theme, in `reference.html`.

## Actions

### Button

A button does one thing, and its words say which.

**Use it** one `main` button per view at most. Everything else is plain. `danger` is for things that end something: delete, revoke, and confirming a root cause, because that turns the thread red for everyone.

**Give it** a verb and its object: "Write report", not "OK". Three words or fewer.

**Keyboard** Enter or Space. A working button keeps focus and its width.

**Don't** put two main buttons side by side, or grey a button out without saying why next to it.

**Build it with** Base UI `Button` with `focusableWhenDisabled` for the working state.

### IconButton

A square button with only an icon.

**Use it** for close, previous and next. Anything less obvious gets words.

**Give it** an icon and an `aria-label` with the same verb a text button would use.

**Keyboard** Enter or Space.

**Build it with** Base UI `Button`, with a `Tooltip` that repeats the label.

### Choice

A row of buttons where exactly one is on.

**Use it** for two to seven short options that fit on one line. More than that is a Select.

**Give it** the options, the chosen one, and a name for the group.

**Keyboard** Tab reaches the group, arrow keys move inside it, Space picks.

**Don't** use it for actions. Pressing one only changes what you see or what a form will save.

**Build it with** Base UI `ToggleGroup`.

## Fields

### TextField

One line or a few lines of text.

**Use it** whenever someone types. The label always stays visible above the field.

**Give it** a label, and a placeholder only as an example, never as the label. An error says how to fix it. When the app filled something in, a `guess` tag says where it came from.

**Keyboard** Tab. Enter sends a form when there is one main button.

**Don't** mark fields with a red star. Say "optional" on the few that are.

**Build it with** Base UI `Field` with `Input`, plus `Field.Error`.

### Password

A password field with a way to look at what you typed.

**Use it** for sign-in and for changing a password. Allow pasting and password managers.

**Give it** a label and the right `autocomplete` value: `current-password` or `new-password`.

**Keyboard** the eye is its own Tab stop.

**Build it with** Base UI `Field` and `Input`.

### Select

Pick one from a list.

**Use it** from eight options up, or where a row of buttons won't fit.

**Give it** a label, the options in an order people expect, and a chosen one. With more than fifteen options, let people type to filter.

**Keyboard** Space opens, arrows move, letters jump, Enter picks, Esc closes.

**Build it with** Base UI `Select`, or `Combobox` with filtering.

### Search

Find a card by any word on it.

**Use it** once, in the top bar.

**Give it** a placeholder that says what it finds. Cards that don't match fade, they never disappear, so the board keeps its shape.

**Keyboard** `/` from anywhere. Enter opens the first match, Esc clears.

**Build it with** Base UI `Input`.

### Checkbox

Tick any number of things.

**Use it** in a list where each row can be on or off, and nothing happens until a button is pressed or the preview next to it changes.

**Give it** a label that makes the whole row clickable. A second line says why a row can't be ticked.

**Keyboard** Space.

**Build it with** Base UI `Checkbox` and `CheckboxGroup`.

### Toggle

Turn one setting on or off, right away.

**Use it** in Settings. It takes effect at once, with no save button.

**Give it** a label that names the thing when it is on.

**Keyboard** Space.

**Build it with** Base UI `Switch`.

### DropArea

Where files land.

**Use it** on the New run page, and as the whole board while a file is dragged over it.

**Give it** one sentence about what may be dropped, and a button, because dropping is never the only way.

**Keyboard** the button opens the file picker. Pasting works anywhere on the board.

**Build it with** a native file input.

## Getting around

### TopBar

The bar at the top of a project.

**Use it** on every page inside a project. It holds the project name, the runs, and at most four buttons on the right.

**Give it** the name, the runs, and counts that are always true. A count of zero is left out.

**Keyboard** Tab goes left to right, then onto the board.

**Don't** add a second row. When it gets narrow, the runs scroll and "Write report" moves into the menu.

**Build it with** Base UI `Toolbar`.

### Tabs

Switch between views of the same thing.

**Use it** inside an opened card. Two to four tabs.

**Give it** one word each, with a count when there is something in it.

**Keyboard** one Tab stop. Left and right switch straight away.

**Build it with** Base UI `Tabs`.

### Outline

The sections of a long page.

**Use it** next to the report and in Settings.

**Give it** the headings as they appear on the page. It follows the scroll.

**Keyboard** each entry is a Tab stop.

**Build it with** links in a `nav`.

### Menu

A short list of actions.

**Use it** where a choice belongs to a spot on the screen, for example after connecting two cards.

**Give it** full sentences where the difference matters. Say what will happen, not which option it is.

**Keyboard** opens with focus on the first row. Up and down move, Enter picks, Esc closes and returns focus.

**Build it with** Base UI `Menu`.

### Tooltip

A few words about the thing under the pointer.

**Use it** for icon buttons, and for values in a chart.

**Give it** under eight words. Nothing in it may be needed to finish a task, because touch screens don't show it.

**Keyboard** shows on focus too, hides on Esc.

**Build it with** Base UI `Tooltip`.

### KeyHint

A key you can press.

**Use it** inside a button, in the Keys list, and nowhere else.

**Give it** the name printed on the key.

**Don't** show it on touch screens.

**Build it with** a `kbd` element.

## Saying something

### Toast

A short line that something happened.

**Use it** after every change on the board, with Undo when it can be undone.

**Give it** what happened, in the past tense. It stays 2 s, 5 s with Undo, 8 s with a second action, and as long as the pointer or focus is on it.

**Keyboard** `Ctrl+Z` undoes too, so nobody has to reach the toast in time.

**Don't** use it for errors that need fixing. Those stay next to the thing that is wrong.

**Build it with** Base UI `Toast`.

### Notice

Something that needs a person before they go on.

**Use it** next to the thing it is about. Orange needs a look, red stopped something, blue is only news.

**Give it** what is wrong, why it matters, and a button that fixes it. For a file or a run, name it and the exact place.

**Keyboard** the buttons are normal Tab stops. Errors are announced at once.

**Don't** apologise, blame, or show an error code without a sentence.

**Build it with** an element with `role="alert"` for errors, `role="status"` for the rest.

### Progress

Shows that work is going on.

**Use it** a bar when the end is known, a dot with words when it is not, grey lines for the first load of a page.

**Give it** what is happening right now, not "Loading".

**Don't** show anything for work that takes less than 300 ms.

**Build it with** Base UI `Progress`.

### Empty

A page or panel with nothing in it yet.

**Use it** the first time someone sees a page, and after they clear it.

**Give it** what will be here, and the button that starts it. The line drawing comes from the data of the campaign, one spoke per minute, so no two are the same.

### Tag

A label on the corner of a card.

**Use it** only while something is under review, for example after Reconcile. It goes away once handled.

**Give it** one to three words, or the value before and after.

## Panels

### Dialog

Asks one thing and blocks the rest until it is answered.

**Use it** for forms with a few fields, and before something that can't be undone. If it can be undone, do it and show a toast with Undo.

**Give it** a title that is the question, one sentence with the consequence, and buttons named after what they do.

**Keyboard** focus goes to the safest button, stays inside, Esc cancels, and focus returns to where it was.

**Don't** stack one on another.

**Build it with** Base UI `Dialog`, or `AlertDialog` before something final.

### SidePanel

The opened card, beside the board.

**Use it** to read and work on one thing while the board stays visible and usable.

**Give it** the kind and who found it, the title, one sentence, the decisions, then tabs. 560 px wide, the full screen on a phone.

**Keyboard** focus goes to the first decision when a key opened it. Esc closes it and puts focus back on the card.

**Build it with** a non-modal Base UI `Drawer`, or a plain `aside`.

### Tray

A small floating panel for things that run beside your work.

**Use it** for the AI tray and loose files.

**Give it** a title, a way to close it, and never more than one screen of content.

**Keyboard** opens with focus inside, Esc closes.

**Don't** open two at once.

**Build it with** Base UI `Popover`.

## Data

### Table

Numbers in rows.

**Use it** for results per action or step, and for before and after.

**Give it** the unit once, in the header. Numbers line up on the right with equal-width digits. A value over its limit is red and bold, so it also reads without colour.

**Don't** colour the good values green. Only what is wrong gets a colour.

**Build it with** a plain `table`, scrolling sideways on a phone.

### Stats

The few numbers that matter most.

**Use it** at the top of a report or a run. Two to four, never more.

**Give it** the number with its unit, and a line that says what it is and what is allowed.

### RunTimeline

All runs of a campaign in the order they happened.

**Use it** in the report and on a project page.

**Give it** name, date, users, and a verdict in words. The dot changes shape as well as colour.

### RunChart

Users, response time, hits and errors on one time axis.

**Use it** for every run and every scenario, always before its table.

**Give it** the series, the start and end time, and any part that is left out of the numbers. Its averages must match the table under it.

**Keyboard** the chart has one text description. Left and right move a time cursor.

**Don't** add a fifth line, or change which colour means what.

**Build it with** uPlot or plain SVG, with colours read from the tokens.

### Bars

One measurement in every run.

**Use it** inside an opened symptom.

**Give it** the runs in order and the value at the end of each bar. Orange is over the limit.

### List

Rows you can open or act on.

**Use it** for connected cards, files, sessions, members and projects.

**Give it** one line per row, two at most, with the state or action at the end.

**Keyboard** each row is a Tab stop. Where a row only has a button, the button is the stop.

**Build it with** plain buttons, or `div` rows with a button inside.

### BeforeAfter

What a change would do.

**Use it** in Reconcile, before someone accepts it.

**Give it** the old and the new sentence. Highlight nothing else.

### Legend

What the colours mean.

**Use it** under a chart, and on the board when it is zoomed out so far that cards lose their text.

**Give it** the names used everywhere else.

## People and the AI

### Author

Who made something.

**Use it** on every card, message and history line.

**Give it** the person icon or the robot icon on a card, initials in a discussion. An AI is always the robot, whichever one it is.

### Message

One entry in a discussion.

**Use it** on the Discussion tab of a card.

**Give it** who, when and the text. Every claim of the AI carries its source. If it has none, it says so.

### Source

The card or file a sentence rests on.

**Use it** right after the claim, in the report and in discussions. A number points at a file on the same card, an icon at a card.

**Give it** the target. Pressing it shows the evidence without leaving the page.

**Keyboard** each one is a Tab stop, with the full name read out.

**Don't** show it in the client version or in an export.

**Build it with** a button that opens a `Popover` or the side panel.

### Suggestion

An idea of the AI that waits for a person.

**Use it** one at a time, while the board moves to the card it is about.

**Give it** the idea, the reason in one or two sentences, and three answers. Accepting only puts it on the board as an open idea.

**Keyboard** A, D and S answer and go to the next. Esc stops.

**Don't** let the AI confirm, rule out or publish anything by itself.

### AskToShow

The AI asks to make something visible to the client.

**Use it** when hiding a finding makes the client version misleading. It is the only way an AI can ask for this.

**Give it** all four parts: what, why, what it means for us, and what happens if it stays hidden. If one is missing, the app refuses the request.

**Don't** leave out the bad news for us.

## The board

### Card

A card is one thought about the test: something seen, suspected, proven or proposed.

**Use it** for everything on the board. There are seven kinds, each with its own colour and icon. In Detective, each kind is also its own piece of paper.

**Give it** a kind, a title someone could say out loud, one or two sentences, and where or when it was seen. Symptoms carry a value and a line over all runs.

**Keyboard** the board is one Tab stop. Arrows move between cards, Enter opens, F fans the files, C connects, Alt with an arrow moves the card.

**Don't** put more than two sentences on a card. The rest belongs in the opened card.

**Build it with** your own component inside a React Flow node.

### CardState

How a card shows what is known about it.

**Use it** the state follows from decisions, nobody picks a look. Suggested cards are dashed. Confirmed cards are solid. Ruled out cards stay on the board, struck through or stamped, so nobody checks the same thing twice.

**Give it** the state. Every state also has a word or a shape, never only a colour.

**Don't** delete what was ruled out.

### CardZoom

What a card shows when you zoom out.

**Use it** above 62% everything. From 62% down to 34% only the kind and a larger title. Below 34% a coloured block, with the name of the problem above it.

**Give it** nothing, it follows the zoom.

**Keyboard** `+`, `-` and `0`.

**Don't** shrink text below what can be read. Show less instead.

### EvidenceFile

One piece of evidence, drawn from numbers.

**Use it** for every file that speaks for or against a card. The eight drawings are curve, log lines, trace, values, bars, heat map, query plan and changed lines.

**Give it** a title, one sentence of what it shows, and a spec. The AI only points at the file and the lines. The app reads the numbers itself, so a drawing can't show something the file doesn't say. A screenshot is shown as it is.

**Don't** let an AI write the SVG or the values.

**Build it with** SVG from a spec, 288 by 152 units.

### Stack

The files under a card.

**Use it** whenever a card has files. The first one shows its name, the others show as edges.

**Give it** the files. Hover, tap or press F fans them out like a hand of cards. Picking one opens the card at that file.

**Keyboard** F opens the fan, left and right move, Enter opens, Esc folds it.

**Don't** fan out on hover while something is being dragged.

**Build it with** your own component, with a spring that overshoots once.

### Thread

The red thread runs from a symptom to its root cause.

**Use it** only when every card on the way is confirmed. It is the one loud thing on the board.

**Give it** the chain. In Casebook and Detective it hangs between pins, in Clean it is a plain curve. Other links only show while one of their cards is selected, so the board stays calm.

**Keyboard** select a card to see its links. They are also listed in the opened card.

**Don't** use this red for anything else on the board.

**Build it with** React Flow edges, or the PixiJS rope from the docs.

### Problem

A problem holds all cards about one thing that went wrong.

**Use it** for every group of symptoms that belong together. The board places the groups, people may move them.

**Give it** a name in plain words, how many cards wait for you, and the answer once there is one. The title grows when you zoom out, and the cards make room, so text never covers a card.

**Keyboard** Page Down and Page Up go from one problem to the next.

**Build it with** a group node.

### Moving

Moving a card, and pulling a line from one to another.

**Use it** drag a card to move it, drag the dot to connect it.

**Give it** nothing. A dashed place shows where it will land. Cards that are in the way move aside, and move back if you change your mind. Cards you placed by hand stay put when the board tidies up.

**Keyboard** Alt with an arrow moves, C connects, Ctrl+Z undoes, Esc cancels a drag.

**Don't** move a card the user placed, unless something would cover it.

## The report

### ReportParagraph

A sentence or two of the report, tied to the cards it rests on.

**Use it** for all text in the report.

**Give it** the text, its sources and who wrote it last. Reading text is 16 on 26 px and at most 75 characters wide.

**Keyboard** Tab reaches it, typing edits it, Esc leaves.

**Don't** put an unproven idea in the report, not even as a maybe.

**Build it with** one `contenteditable` block per paragraph, or your editor's own.

### Slide

An exported slide in the style of the team that exports it.

**Use it** for the PowerPoint and PDF export. It looks the same whatever theme someone uses in the app.

**Give it** 960 by 540 units. The `deck-` tokens and the typeface of the template, nothing from the themes. Order: cover, content, summary, design, overview, then per run a divider, chart and table for the whole run and for every scenario, then observations, conclusion and recommendations.

**Don't** put sources, icons of the app, or anything unproven on a slide.

**Build it with** Typst or a PowerPoint template on the server.

## Foundations

### Icon

One set of line icons, drawn on a 16 px grid.

**Use it** 15 px next to text, 18 px in icon buttons, 22 px alone.

**Give it** a name. Lines are 1.6 thick with round ends, in the colour of the text. The same thing always has the same icon.

**Don't** use emoji, filled icons or a logo of an AI vendor.

**Build it with** the SVG paths in `icons.json`, or the closest Lucide icon for anything new.

### LineWork

Fine line drawings for empty space.

**Use it** behind an empty page, the first summary, the report title and the cover slide. At 12 to 45% strength, in the text colour.

**Give it** the campaign. The spokes are its response times, one per minute, so the drawing belongs to the test. Clean shows it only on empty pages.

**Don't** let it touch text, or show two in one view.

**Build it with** SVG from the run data.
