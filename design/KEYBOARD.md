# Keyboard

Everything works without a mouse. The board is one Tab stop, and the arrow keys move inside it.

## On the board

| Key | What it does |
| --- | --- |
| Arrow keys | Go to the nearest card in that direction. The board follows. |
| Page Down, Page Up | Go to the next or last problem. |
| Enter | Open the card. |
| F | Fan out its files. Left and right move through them, Enter opens one, Esc folds them. |
| C | Connect the card. Arrows then stop only on cards it can be connected to, Enter picks one, Esc cancels. |
| Alt with an arrow | Move the card. The others make room. |
| N | New card, in the problem nearest to the middle of the screen. |
| / | Find a card. Enter opens the first match, Esc clears. |
| + and - and 0 | Zoom in, zoom out, fit everything. |
| Ctrl or Cmd with Z | Undo the last change. |
| ? | List all keys. |
| Esc | Close whatever is open, one thing at a time. |

## While reviewing suggestions

A accepts, D denies, S leaves it for later. Each one moves on to the next. In Reconcile, A and D do the same.

## Where focus goes

- A panel opened with a key takes focus on its first decision. Closing it returns focus to the card.
- A dialog keeps Tab inside, and Esc returns focus to the button that opened it.
- After a menu or a fan closes, focus is back where it was.
- If a mouse opened something, focus stays put, so the board never jumps.
- Letters never act while someone types in a field.

## What a screen reader hears

- A card reads as one sentence: "Hypothesis: Connection pool exhausted. Confirmed. 8 files."
- Toasts are announced politely, errors at once.
- Charts and evidence drawings carry one sentence that says what they show.
- Every link on the board is also a row in the opened card, so nobody needs to see the lines.
