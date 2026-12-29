# Style

Redthread is a board where an engineer and an AI find out why a performance test went wrong. It is a work tool first. The detective idea lives on the board: cards, stacks of evidence, and one red thread. Everywhere else it only shows in the typefaces and colours.

## The rules that matter most

1. **The red thread is the loudest thing in the app.** `thread` appears only where every card on the way is confirmed. Nothing else on the board uses that red.
2. **Colour says what something is, never how nice it looks.** A colour always comes with a word, an icon or a shape.
3. **Text never covers a card, and a card never covers text.** If there is no room, show less. Never shrink.
4. **The AI suggests, people decide.** Everything from the AI carries the robot icon, and is dashed until someone accepts it.
5. **Every claim shows its source.** One press away, wherever the claim stands.
6. **Anything can be undone**, and nothing disappears without a trace. Ruled out cards stay on the board.

## Three themes

Each person picks a theme for themselves. The words, sizes and behaviour stay the same.

- **Casebook** is the default: dark blue, `Bodoni Moda` titles, pins and hanging thread.
- **Clean** is near black and flat, with `Geist` for everything and no decoration on the board.
- **Detective** is a brown board with paper. Each kind of card is its own piece of paper: clippings, index cards, tags and sticky notes.

A component reads tokens and doesn't know which theme is on. Only cards, files and the thread have rules of their own per theme.

## Colour

- Surfaces start with `surface-`, text on them is `ink` and `ink-muted`.
- On the top bar use `on-bar`, directly on the board use `on-board`. The colours of the panels are too dark there in Detective.
- `action` is the one main button of a view. On the bar and on the board it is `action-on-board`.
- Kinds of cards: `symptom` orange, `hypothesis` purple, `cause` red, `good` green, `change` teal, `question` yellow, `note` grey.
- Two of these have a second job. `symptom` also marks what speaks against something or needs a look. `good` also marks what speaks for something, and a limit that holds.
- `cause` as text also marks a number over its limit. `danger` is only the fill of a button.
- `info` is for the AI at work and for lines in a chart that are neither good nor bad.
- Only `thread-shadow`, `thread-shine`, `board-dot` and the `border-` colours except `border-field` are decoration.
- `deck-` colours are for exported slides and nowhere else. The values here are neutral defaults. A team replaces them with its own template.

## Type

Seven sizes: 13, 14, 16, 20, 26, 32 and 44. Nothing is smaller than 13.

- `text-base` for most of the app, `text-sm` for second lines, `text-lg` for card titles and for anything read as sentences.
- Titles use `font-title`, which changes with the theme. Buttons, fields, tables and menus are `Geist` in every theme.
- Numbers that line up use equal-width digits.
- Sentence case everywhere. No capitals for labels.

## Space, size and corners

- Space comes in ten steps: 2, 4, 6, 8, 12, 16, 20, 24, 32, 48. Each token is named after its value.
- Controls are 32, 36 or 44 high. On a touch screen they grow to 40, 44 and 48.
- Three corners: `radius-s` for tags and key hints, `radius-m` for buttons, fields and cards, `radius-l` for panels and dialogs. Dots, avatars and tags are round.
- A card is always 280 wide.

## Motion

- `speed-fast` for hover, `speed-base` for things that open, `speed-slow` for things that move on the board, `speed-thread` for the thread being drawn.
- Motion shows what changed or where something went. Nothing moves to look lively.
- `ease-spring` overshoots once, and only when a card lands, or files fan out and one of them rises.
- With reduced motion, everything is simply there, unless the person chose otherwise.

## Words

- Plain words that a tester, a developer and a manager all understand. The same words for everyone.
- Buttons say what they do: "Rule out", "Write report", "Move it".
- Toasts say what happened: "Ruled out", with Undo.
- Errors say what is wrong and how to fix it: "Line 48,112 has 9 columns, the others have 17."
- Names that never change: symptom, hypothesis, root cause, recommendation, change, open question, note, problem, run, for and against.
- The report never sounds unsure. It states what was measured and what is confirmed. Open ideas stay on the board.

## Icons and drawings

- Line icons on a 16 px grid, 1.6 thick, in the colour of the text. No emoji and no logos of AI vendors.
- The fine line drawings come from the data of the campaign. They fill empty pages, never sit behind text, and never appear twice in one view.

## Focus

- Every control shows a solid 3 px ring: `focus` on panels and cards, `focus-on-board` on the bar and the board.
- KEYBOARD.md lists every key. CONTRAST.md has every measured pair.

