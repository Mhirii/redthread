# Showing many cards to the client

Status: approved in its frame, at most 2 hours with tests and review.

**Goal.** An editor shows all that the client should see in one go, instead of five or six presses for each card.

**Scope**
- A button "Show to the client" in the bar of the report, in the client version. It opens a list of the cards that only the team sees: root causes first, then symptoms, then the others. All ticks are off.
- A root cause brings the way to it along: the confirmed hypotheses and the symptoms it explains. The row names them. Their own ticks are on and can't be taken off while the cause is ticked.
- A card that isn't confirmed or that nobody checked has no tick, and says why. If one is on the way to a cause, the row of the cause says that it stays with the team.
- "All root causes with their chain" sets those ticks with one press.
- Then the dialog that a single card has, with all that the client will read, and one press to show it. The changes are those of a single card, sent as one step.
- The summary slide leaves out the share of failed requests when none failed.

**One undo.** [domain.md](../domain.md#undo-and-redo) says that undo never takes back what was made public, and that a card has to be made internal on purpose. This stays. So the message afterwards has a button "Make internal again", which hides exactly these cards and links again in one step. Ctrl+Z skips them as before.

**Out of scope.** Checking or confirming in the list, names of problems, private cards, showing from the board, new rules or routes.

**Acceptance criteria**
- [x] Two causes with their symptoms are public after four presses from the report, as one step in the history.
- [x] The dialog shows every card before anything is shown, also those that come along.
- [x] A card that nobody checked or confirmed can't be ticked and is still internal afterwards. The server refuses it as well.
- [x] "Make internal again" hides exactly what was shown by this step.
- [x] The list works by keyboard and passes the accessibility check in every theme.

**Tests.** Unit tests for the choice of cards, one browser test on the real report, a gallery entry.
